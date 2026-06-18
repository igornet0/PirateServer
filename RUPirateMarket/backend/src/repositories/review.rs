use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    domain::{Review, ReviewDetail},
    error::{AppError, AppResult},
};

#[derive(Clone)]
pub struct ReviewRepository {
    pool: PgPool,
}

impl ReviewRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn list_for_product(&self, product_id: Uuid) -> AppResult<Vec<ReviewDetail>> {
        let reviews = sqlx::query_as::<_, ReviewDetail>(
            r#"
            SELECT r.id, u.name as user_name, r.rating, r.comment, r.created_at
            FROM reviews r
            INNER JOIN users u ON u.id = r.user_id
            WHERE r.product_id = $1
            ORDER BY r.created_at DESC
            "#,
        )
        .bind(product_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(reviews)
    }

    pub async fn create(
        &self,
        user_id: Uuid,
        product_id: Uuid,
        rating: i32,
        comment: Option<&str>,
    ) -> AppResult<Review> {
        let review = sqlx::query_as::<_, Review>(
            r#"
            INSERT INTO reviews (user_id, product_id, rating, comment)
            VALUES ($1, $2, $3, $4)
            RETURNING *
            "#,
        )
        .bind(user_id)
        .bind(product_id)
        .bind(rating)
        .bind(comment)
        .fetch_one(&self.pool)
        .await?;

        self.update_product_rating(product_id).await?;
        Ok(review)
    }

    async fn update_product_rating(&self, product_id: Uuid) -> AppResult<()> {
        sqlx::query(
            r#"
            UPDATE products SET
                rating = (SELECT COALESCE(AVG(rating), 0) FROM reviews WHERE product_id = $1),
                review_count = (SELECT COUNT(*) FROM reviews WHERE product_id = $1),
                updated_at = NOW()
            WHERE id = $1
            "#,
        )
        .bind(product_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn delete(&self, id: Uuid) -> AppResult<()> {
        let product_id: Option<Uuid> =
            sqlx::query_scalar("SELECT product_id FROM reviews WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await?;

        let Some(product_id) = product_id else {
            return Err(AppError::NotFound("Review not found".into()));
        };

        sqlx::query("DELETE FROM reviews WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?;

        self.update_product_rating(product_id).await?;
        Ok(())
    }
}
