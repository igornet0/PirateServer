use uuid::Uuid;
use validator::Validate;

use crate::{
    api::dto::cart::{AddToCartRequest, UpdateCartItemRequest},
    domain::CartItemDetail,
    error::{AppError, AppResult},
    repositories::CartRepository,
};

#[derive(Clone)]
pub struct CartService {
    repo: CartRepository,
}

impl CartService {
    pub fn new(repo: CartRepository) -> Self {
        Self { repo }
    }

    pub async fn list(&self, user_id: Uuid) -> AppResult<Vec<CartItemDetail>> {
        self.repo.list(user_id).await
    }

    pub async fn add(&self, user_id: Uuid, req: AddToCartRequest) -> AppResult<()> {
        req.validate()
            .map_err(|e| AppError::BadRequest(e.to_string()))?;
        self.repo.add(user_id, req.product_id, req.quantity).await
    }

    pub async fn update(&self, user_id: Uuid, item_id: Uuid, req: UpdateCartItemRequest) -> AppResult<()> {
        req.validate()
            .map_err(|e| AppError::BadRequest(e.to_string()))?;
        self.repo.update_quantity(user_id, item_id, req.quantity).await
    }

    pub async fn remove(&self, user_id: Uuid, item_id: Uuid) -> AppResult<()> {
        self.repo.remove(user_id, item_id).await
    }

    pub async fn clear(&self, user_id: Uuid) -> AppResult<()> {
        self.repo.clear(user_id).await
    }
}
