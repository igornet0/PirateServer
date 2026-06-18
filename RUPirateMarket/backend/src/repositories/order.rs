use rust_decimal::Decimal;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    domain::{DashboardStats, Order, OrderDetail, OrderItemDetail, DEMO_NOTICE},
    error::{AppError, AppResult},
};

#[derive(Clone)]
pub struct OrderRepository {
    pool: PgPool,
}

impl OrderRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn list_for_user(&self, user_id: Uuid) -> AppResult<Vec<Order>> {
        let orders = sqlx::query_as::<_, Order>(
            "SELECT * FROM orders WHERE user_id = $1 ORDER BY created_at DESC",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(orders)
    }

    pub async fn list_all(&self) -> AppResult<Vec<Order>> {
        let orders = sqlx::query_as::<_, Order>(
            "SELECT * FROM orders ORDER BY created_at DESC",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(orders)
    }

    pub async fn find_by_id(&self, id: Uuid) -> AppResult<Option<OrderDetail>> {
        let order = sqlx::query_as::<_, Order>("SELECT * FROM orders WHERE id = $1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;

        let Some(order) = order else {
            return Ok(None);
        };

        let items = sqlx::query_as::<_, OrderItemDetail>(
            r#"
            SELECT oi.id, oi.product_id, p.name as product_name, oi.quantity, oi.price
            FROM order_items oi
            INNER JOIN products p ON p.id = oi.product_id
            WHERE oi.order_id = $1
            "#,
        )
        .bind(id)
        .fetch_all(&self.pool)
        .await?;

        Ok(Some(OrderDetail {
            order,
            items,
            demo_label: "Demo Order".into(),
        }))
    }

    pub async fn create(
        &self,
        user_id: Uuid,
        customer_name: &str,
        customer_email: &str,
        customer_phone: Option<&str>,
        shipping_address: &str,
        payment_method: &str,
        items: &[(Uuid, i32, Decimal)],
    ) -> AppResult<OrderDetail> {
        let total: Decimal = items.iter().map(|(_, qty, price)| *price * Decimal::from(*qty)).sum();

        let mut tx = self.pool.begin().await?;

        let order = sqlx::query_as::<_, Order>(
            r#"
            INSERT INTO orders (user_id, status, total, is_demo_order, customer_name, customer_email, customer_phone, shipping_address, payment_method)
            VALUES ($1, 'demo_completed', $2, TRUE, $3, $4, $5, $6, $7)
            RETURNING *
            "#,
        )
        .bind(user_id)
        .bind(total)
        .bind(customer_name)
        .bind(customer_email)
        .bind(customer_phone)
        .bind(shipping_address)
        .bind(payment_method)
        .fetch_one(&mut *tx)
        .await?;

        for (product_id, quantity, price) in items {
            sqlx::query(
                "INSERT INTO order_items (order_id, product_id, quantity, price) VALUES ($1, $2, $3, $4)",
            )
            .bind(order.id)
            .bind(product_id)
            .bind(quantity)
            .bind(price)
            .execute(&mut *tx)
            .await?;
        }

        tx.commit().await?;

        self.find_by_id(order.id)
            .await?
            .ok_or_else(|| AppError::Internal("Failed to load created order".into()))
    }

    pub async fn update_status(&self, id: Uuid, status: &str) -> AppResult<Order> {
        let order = sqlx::query_as::<_, Order>(
            "UPDATE orders SET status = $2, updated_at = NOW() WHERE id = $1 RETURNING *",
        )
        .bind(id)
        .bind(status)
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Order not found".into()))?;
        Ok(order)
    }

    pub async fn delete(&self, id: Uuid) -> AppResult<()> {
        let result = sqlx::query("DELETE FROM orders WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        if result.rows_affected() == 0 {
            return Err(AppError::NotFound("Order not found".into()));
        }
        Ok(())
    }

    pub async fn dashboard_stats(&self) -> AppResult<DashboardStats> {
        let products_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM products")
            .fetch_one(&self.pool)
            .await?;
        let orders_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM orders")
            .fetch_one(&self.pool)
            .await?;
        let users_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
            .fetch_one(&self.pool)
            .await?;
        let revenue_total: Decimal =
            sqlx::query_scalar("SELECT COALESCE(SUM(total), 0) FROM orders")
                .fetch_one(&self.pool)
                .await?;

        Ok(DashboardStats {
            products_count,
            orders_count,
            users_count,
            revenue_total,
            demo_notice: DEMO_NOTICE.into(),
        })
    }

    pub async fn count(&self) -> AppResult<i64> {
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM orders")
            .fetch_one(&self.pool)
            .await?;
        Ok(count)
    }
}
