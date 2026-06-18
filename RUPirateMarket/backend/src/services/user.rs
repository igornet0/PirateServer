use uuid::Uuid;
use validator::Validate;

use crate::{
    api::dto::user::UpdateUserRequest,
    domain::UserPublic,
    error::{AppError, AppResult},
    repositories::UserRepository,
};

#[derive(Clone)]
pub struct UserService {
    repo: UserRepository,
}

impl UserService {
    pub fn new(repo: UserRepository) -> Self {
        Self { repo }
    }

    pub async fn list(&self) -> AppResult<Vec<UserPublic>> {
        self.repo.list().await
    }

    pub async fn get(&self, id: Uuid) -> AppResult<UserPublic> {
        self.repo
            .find_by_id(id)
            .await?
            .ok_or_else(|| AppError::NotFound("User not found".into()))
    }

    pub async fn update(&self, id: Uuid, req: UpdateUserRequest) -> AppResult<UserPublic> {
        req.validate()
            .map_err(|e| AppError::BadRequest(e.to_string()))?;
        self.repo
            .update(
                id,
                &req.name,
                req.is_active.unwrap_or(true),
                req.role_id.unwrap_or(1),
            )
            .await
    }

    pub async fn delete(&self, id: Uuid) -> AppResult<()> {
        self.repo.delete(id).await
    }
}
