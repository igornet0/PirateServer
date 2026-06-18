use uuid::Uuid;

use crate::{
    domain::WishlistItemDetail,
    error::AppResult,
    repositories::WishlistRepository,
};

#[derive(Clone)]
pub struct WishlistService {
    repo: WishlistRepository,
}

impl WishlistService {
    pub fn new(repo: WishlistRepository) -> Self {
        Self { repo }
    }

    pub async fn list(&self, user_id: Uuid) -> AppResult<Vec<WishlistItemDetail>> {
        self.repo.list(user_id).await
    }

    pub async fn add(&self, user_id: Uuid, product_id: Uuid) -> AppResult<()> {
        self.repo.add(user_id, product_id).await
    }

    pub async fn remove(&self, user_id: Uuid, product_id: Uuid) -> AppResult<()> {
        self.repo.remove(user_id, product_id).await
    }
}
