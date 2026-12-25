use rust_decimal::Decimal;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    domain::{HomeStats, Product, ProductDetail, ProductImage},
    error::{AppError, AppResult},
};

#[derive(Clone)]
pub struct ProductRepository {
    pool: PgPool,
}

#[derive(Debug, Clone)]
pub struct ProductFilter {
    pub search: Option<String>,
    pub category_id: Option<Uuid>,
    pub featured: Option<bool>,
    pub trending: Option<bool>,
    pub is_new: Option<bool>,
    pub sort: String,
    pub page: i64,
    pub per_page: i64,
}

impl ProductRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn list(&self, filter: &ProductFilter) -> AppResult<(Vec<Product>, i64)> {
        let offset = (filter.page - 1).max(0) * filter.per_page;
        let search = filter.search.as_deref().unwrap_or("");
        let search_pattern = format!("%{search}%");

        let sort_clause = match filter.sort.as_str() {
            "price_asc" => "p.price ASC",
            "price_desc" => "p.price DESC",
            "rating" => "p.rating DESC",
            "newest" => "p.created_at DESC",
            _ => "p.name ASC",
        };

        let total: i64 = sqlx::query_scalar(
            r#"
            SELECT COUNT(*) FROM products p
            WHERE ($1 = '' OR p.name ILIKE $2 OR p.description ILIKE $2)
              AND ($3::uuid IS NULL OR p.category_id = $3)
              AND ($4::bool IS NULL OR p.featured = $4)
              AND ($5::bool IS NULL OR p.trending = $5)
              AND ($6::bool IS NULL OR p.is_new = $6)
            "#,
        )
        .bind(search)
        .bind(&search_pattern)
        .bind(filter.category_id)
        .bind(filter.featured)
        .bind(filter.trending)
        .bind(filter.is_new)
        .fetch_one(&self.pool)
        .await?;

        let query = format!(
            r#"
            SELECT p.* FROM products p
            WHERE ($1 = '' OR p.name ILIKE $2 OR p.description ILIKE $2)
              AND ($3::uuid IS NULL OR p.category_id = $3)
              AND ($4::bool IS NULL OR p.featured = $4)
              AND ($5::bool IS NULL OR p.trending = $5)
              AND ($6::bool IS NULL OR p.is_new = $6)
            ORDER BY {sort_clause}
            LIMIT $7 OFFSET $8
            "#
        );

        let products = sqlx::query_as::<_, Product>(&query)
            .bind(search)
            .bind(&search_pattern)
            .bind(filter.category_id)
            .bind(filter.featured)
            .bind(filter.trending)
            .bind(filter.is_new)
            .bind(filter.per_page)
            .bind(offset)
            .fetch_all(&self.pool)
            .await?;

        Ok((products, total))
    }

    pub async fn find_by_id(&self, id: Uuid) -> AppResult<Option<ProductDetail>> {
        let product = sqlx::query_as::<_, Product>("SELECT * FROM products WHERE id = $1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;

        let Some(product) = product else {
            return Ok(None);
        };

        let category_name: String =
            sqlx::query_scalar("SELECT name FROM categories WHERE id = $1")
                .bind(product.category_id)
                .fetch_one(&self.pool)
                .await?;

        let images = sqlx::query_as::<_, ProductImage>(
            "SELECT * FROM product_images WHERE product_id = $1 ORDER BY sort_order",
        )
        .bind(id)
        .fetch_all(&self.pool)
        .await?;

        Ok(Some(ProductDetail {
            product,
            category_name,
            images,
        }))
    }

    pub async fn create(
        &self,
        name: &str,
        slug: &str,
        description: &str,
        price: Decimal,
        category_id: Uuid,
        stock: i32,
        featured: bool,
        trending: bool,
        is_new: bool,
        image_urls: &[String],
    ) -> AppResult<ProductDetail> {
        let mut tx = self.pool.begin().await?;

        let product = sqlx::query_as::<_, Product>(
            r#"
            INSERT INTO products (name, slug, description, price, category_id, stock, featured, trending, is_new)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            RETURNING *
            "#,
        )
        .bind(name)
        .bind(slug)
        .bind(description)
        .bind(price)
        .bind(category_id)
        .bind(stock)
        .bind(featured)
        .bind(trending)
        .bind(is_new)
        .fetch_one(&mut *tx)
        .await?;

        for (i, url) in image_urls.iter().enumerate() {
            sqlx::query(
                "INSERT INTO product_images (product_id, url, is_primary, sort_order) VALUES ($1, $2, $3, $4)",
            )
            .bind(product.id)
            .bind(url)
            .bind(i == 0)
            .bind(i as i32)
            .execute(&mut *tx)
            .await?;
        }

        // Default unlimited edition + personal license for new catalog items
        let edition_id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO editions (product_id, name, edition_type, max_supply, primary_price, currency)
            VALUES ($1, 'Standard', 'unlimited', NULL, $2, 'USD')
            RETURNING id
            "#,
        )
        .bind(product.id)
        .bind(price)
        .fetch_one(&mut *tx)
        .await?;

        sqlx::query(
            r#"
            INSERT INTO license_tiers (edition_id, code, name, description, price, currency, transferable, sort_order)
            VALUES ($1, 'personal', 'Personal', 'Personal use license', $2, 'USD', TRUE, 0)
            "#,
        )
        .bind(edition_id)
        .bind(price)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        self.find_by_id(product.id)
            .await?
            .ok_or_else(|| AppError::Internal("Failed to load created product".into()))
    }

    pub async fn update(
        &self,
        id: Uuid,
        name: &str,
        slug: &str,
        description: &str,
        price: Decimal,
        category_id: Uuid,
        stock: i32,
        featured: bool,
        trending: bool,
        is_new: bool,
    ) -> AppResult<ProductDetail> {
        sqlx::query(
            r#"
            UPDATE products SET
                name = $2, slug = $3, description = $4, price = $5,
                category_id = $6, stock = $7, featured = $8, trending = $9,
                is_new = $10, updated_at = NOW()
            WHERE id = $1
            "#,
        )
        .bind(id)
        .bind(name)
        .bind(slug)
        .bind(description)
        .bind(price)
        .bind(category_id)
        .bind(stock)
        .bind(featured)
        .bind(trending)
        .bind(is_new)
        .execute(&self.pool)
        .await?;

        self.find_by_id(id)
            .await?
            .ok_or_else(|| AppError::NotFound("Product not found".into()))
    }

    pub async fn delete(&self, id: Uuid) -> AppResult<()> {
        let result = sqlx::query("DELETE FROM products WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        if result.rows_affected() == 0 {
            return Err(AppError::NotFound("Product not found".into()));
        }
        Ok(())
    }

    pub async fn related(&self, category_id: Uuid, exclude_id: Uuid, limit: i64) -> AppResult<Vec<Product>> {
        let products = sqlx::query_as::<_, Product>(
            r#"
            SELECT * FROM products
            WHERE category_id = $1 AND id != $2
            ORDER BY rating DESC
            LIMIT $3
            "#,
        )
        .bind(category_id)
        .bind(exclude_id)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(products)
    }

    pub async fn record_view(&self, user_id: Uuid, product_id: Uuid) -> AppResult<()> {
        sqlx::query(
            r#"
            INSERT INTO recently_viewed (user_id, product_id, viewed_at)
            VALUES ($1, $2, NOW())
            ON CONFLICT (user_id, product_id) DO UPDATE SET viewed_at = NOW()
            "#,
        )
        .bind(user_id)
        .bind(product_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn recently_viewed(&self, user_id: Uuid, limit: i64) -> AppResult<Vec<Product>> {
        let products = sqlx::query_as::<_, Product>(
            r#"
            SELECT p.* FROM products p
            INNER JOIN recently_viewed rv ON rv.product_id = p.id
            WHERE rv.user_id = $1
            ORDER BY rv.viewed_at DESC
            LIMIT $2
            "#,
        )
        .bind(user_id)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(products)
    }

    pub async fn home_stats(&self) -> AppResult<HomeStats> {
        let products_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM products")
            .fetch_one(&self.pool)
            .await?;
        let categories_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM categories")
            .fetch_one(&self.pool)
            .await?;
        let orders_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM orders")
            .fetch_one(&self.pool)
            .await?;
        let happy_customers: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE role_id = 1")
            .fetch_one(&self.pool)
            .await?;

        Ok(HomeStats {
            products_count,
            categories_count,
            orders_count,
            happy_customers,
        })
    }

    pub async fn count(&self) -> AppResult<i64> {
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM products")
            .fetch_one(&self.pool)
            .await?;
        Ok(count)
    }
}
