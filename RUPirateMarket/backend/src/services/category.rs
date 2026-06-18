use uuid::Uuid;
use validator::Validate;

use crate::{
    api::dto::category::{CreateCategoryRequest, UpdateCategoryRequest},
    domain::Category,
    error::{AppError, AppResult},
    repositories::CategoryRepository,
};

#[derive(Clone)]
pub struct CategoryService {
    repo: CategoryRepository,
}

impl CategoryService {
    pub fn new(repo: CategoryRepository) -> Self {
        Self { repo }
    }

    pub async fn list(&self) -> AppResult<Vec<Category>> {
        self.repo.list().await
    }

    pub async fn get(&self, id: Uuid) -> AppResult<Category> {
        self.repo
            .find_by_id(id)
            .await?
            .ok_or_else(|| AppError::NotFound("Category not found".into()))
    }

    pub async fn create(&self, req: CreateCategoryRequest) -> AppResult<Category> {
        req.validate()
            .map_err(|e| AppError::BadRequest(e.to_string()))?;
        let slug = req.slug.unwrap_or_else(|| slugify(&req.name));
        self.repo
            .create(
                &req.name,
                &slug,
                req.description.as_deref(),
                req.image_url.as_deref(),
            )
            .await
    }

    pub async fn update(&self, id: Uuid, req: UpdateCategoryRequest) -> AppResult<Category> {
        req.validate()
            .map_err(|e| AppError::BadRequest(e.to_string()))?;
        let existing = self.get(id).await?;
        let slug = req
            .slug
            .or_else(|| req.name.as_ref().map(|n| slugify(n)))
            .unwrap_or(existing.slug);
        self.repo
            .update(
                id,
                req.name.as_deref().unwrap_or(&existing.name),
                &slug,
                req.description.as_deref().or(existing.description.as_deref()),
                req.image_url.as_deref().or(existing.image_url.as_deref()),
            )
            .await
    }

    pub async fn delete(&self, id: Uuid) -> AppResult<()> {
        self.repo.delete(id).await
    }
}

fn slugify(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}
