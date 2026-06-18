use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    domain::WishlistItemDetail,
    error::AppResult,
};

#[derive(Clone)]
pub struct WishlistRepository {
    pool: PgPool,
}

impl WishlistRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn list(&self, user_id: Uuid) -> AppResult<Vec<WishlistItemDetail>> {
        let items = sqlx::query_as::<_, WishlistItemDetail>(
            r#"
            SELECT
                w.product_id, p.name, p.price,
                (SELECT url FROM product_images WHERE product_id = p.id AND is_primary = TRUE LIMIT 1) as image_url,
                p.rating
            FROM wishlist w
            INNER JOIN products p ON p.id = w.product_id
            WHERE w.user_id = $1
            ORDER BY w.created_at DESC
            "#,
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(items)
    }

    pub async fn add(&self, user_id: Uuid, product_id: Uuid) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO wishlist (user_id, product_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        )
        .bind(user_id)
        .bind(product_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn remove(&self, user_id: Uuid, product_id: Uuid) -> AppResult<()> {
        sqlx::query("DELETE FROM wishlist WHERE user_id = $1 AND product_id = $2")
            .bind(user_id)
            .bind(product_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
