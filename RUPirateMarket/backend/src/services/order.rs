use uuid::Uuid;
use validator::Validate;

use crate::{
    api::dto::order::{CheckoutRequest, UpdateOrderStatusRequest},
    domain::{Order, OrderDetail},
    error::{AppError, AppResult},
    repositories::{CartRepository, OrderRepository},
};

#[derive(Clone)]
pub struct OrderService {
    repo: OrderRepository,
    cart_repo: CartRepository,
}

impl OrderService {
    pub fn new(repo: OrderRepository, cart_repo: CartRepository) -> Self {
        Self { repo, cart_repo }
    }

    pub async fn list_for_user(&self, user_id: Uuid) -> AppResult<Vec<Order>> {
        self.repo.list_for_user(user_id).await
    }

    pub async fn list_all(&self) -> AppResult<Vec<Order>> {
        self.repo.list_all().await
    }

    pub async fn get(&self, id: Uuid) -> AppResult<OrderDetail> {
        self.repo
            .find_by_id(id)
            .await?
            .ok_or_else(|| AppError::NotFound("Order not found".into()))
    }

    pub async fn checkout(&self, user_id: Uuid, req: CheckoutRequest) -> AppResult<OrderDetail> {
        req.validate()
            .map_err(|e| AppError::BadRequest(e.to_string()))?;

        let cart_items = self.cart_repo.list(user_id).await?;
        if cart_items.is_empty() {
            return Err(AppError::BadRequest("Cart is empty".into()));
        }

        let items: Vec<_> = cart_items
            .iter()
            .map(|item| (item.product_id, item.quantity, item.price))
            .collect();

        let order = self
            .repo
            .create(
                user_id,
                &req.name,
                &req.email,
                req.phone.as_deref(),
                &req.address,
                &req.payment_method,
                &items,
            )
            .await?;

        self.cart_repo.clear(user_id).await?;
        Ok(order)
    }

    pub async fn update_status(&self, id: Uuid, req: UpdateOrderStatusRequest) -> AppResult<Order> {
        req.validate()
            .map_err(|e| AppError::BadRequest(e.to_string()))?;
        self.repo.update_status(id, &req.status).await
    }

    pub async fn delete(&self, id: Uuid) -> AppResult<()> {
        self.repo.delete(id).await
    }

    pub async fn dashboard_stats(&self) -> AppResult<crate::domain::DashboardStats> {
        self.repo.dashboard_stats().await
    }
}
