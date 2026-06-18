use uuid::Uuid;
use validator::Validate;

use crate::{
    api::dto::review::CreateReviewRequest,
    domain::{Review, ReviewDetail},
    error::{AppError, AppResult},
    repositories::ReviewRepository,
};

#[derive(Clone)]
pub struct ReviewService {
    repo: ReviewRepository,
}

impl ReviewService {
    pub fn new(repo: ReviewRepository) -> Self {
        Self { repo }
    }

    pub async fn list_for_product(&self, product_id: Uuid) -> AppResult<Vec<ReviewDetail>> {
        self.repo.list_for_product(product_id).await
    }

    pub async fn create(
        &self,
        user_id: Uuid,
        product_id: Uuid,
        req: CreateReviewRequest,
    ) -> AppResult<Review> {
        req.validate()
            .map_err(|e| AppError::BadRequest(e.to_string()))?;
        self.repo
            .create(user_id, product_id, req.rating, req.comment.as_deref())
            .await
    }

    pub async fn delete(&self, id: Uuid) -> AppResult<()> {
        self.repo.delete(id).await
    }
}
