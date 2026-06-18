use uuid::Uuid;

use crate::{
    domain::Notification,
    error::AppResult,
    repositories::NotificationRepository,
};

#[derive(Clone)]
pub struct NotificationService {
    repo: NotificationRepository,
}

impl NotificationService {
    pub fn new(repo: NotificationRepository) -> Self {
        Self { repo }
    }

    pub async fn list(&self, user_id: Uuid) -> AppResult<Vec<Notification>> {
        self.repo.list(user_id).await
    }

    pub async fn create(&self, user_id: Uuid, title: &str, message: &str) -> AppResult<Notification> {
        self.repo.create(user_id, title, message).await
    }

    pub async fn mark_read(&self, user_id: Uuid, id: Uuid) -> AppResult<()> {
        self.repo.mark_read(user_id, id).await
    }

    pub async fn mark_all_read(&self, user_id: Uuid) -> AppResult<()> {
        self.repo.mark_all_read(user_id).await
    }
}
