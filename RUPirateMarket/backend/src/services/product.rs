use uuid::Uuid;
use validator::Validate;

use crate::{
    api::dto::product::{CreateProductRequest, ProductListQuery, UpdateProductRequest},
    domain::{PaginatedResponse, Product, ProductDetail},
    error::{AppError, AppResult},
    repositories::{ProductFilter, ProductRepository},
};

#[derive(Clone)]
pub struct ProductService {
    repo: ProductRepository,
}

impl ProductService {
    pub fn new(repo: ProductRepository) -> Self {
        Self { repo }
    }

    pub async fn list(&self, query: ProductListQuery) -> AppResult<PaginatedResponse<Product>> {
        let filter = ProductFilter {
            search: query.search,
            category_id: query.category_id,
            featured: query.featured,
            trending: query.trending,
            is_new: query.is_new,
            sort: query.sort.unwrap_or_else(|| "name".into()),
            page: query.page.unwrap_or(1),
            per_page: query.per_page.unwrap_or(12).min(100),
        };

        let (items, total) = self.repo.list(&filter).await?;
        let per_page = filter.per_page;
        let total_pages = (total + per_page - 1) / per_page;

        Ok(PaginatedResponse {
            items,
            total,
            page: filter.page,
            per_page,
            total_pages,
        })
    }

    pub async fn get(&self, id: Uuid) -> AppResult<ProductDetail> {
        self.repo
            .find_by_id(id)
            .await?
            .ok_or_else(|| AppError::NotFound("Product not found".into()))
    }

    pub async fn create(&self, req: CreateProductRequest) -> AppResult<ProductDetail> {
        req.validate()
            .map_err(|e| AppError::BadRequest(e.to_string()))?;

        let slug = slugify(&req.name);
        let image_urls = req.image_urls.unwrap_or_default();

        self.repo
            .create(
                &req.name,
                &slug,
                &req.description,
                req.price,
                req.category_id,
                req.stock,
                req.featured.unwrap_or(false),
                req.trending.unwrap_or(false),
                req.is_new.unwrap_or(true),
                &image_urls,
            )
            .await
    }

    pub async fn update(&self, id: Uuid, req: UpdateProductRequest) -> AppResult<ProductDetail> {
        req.validate()
            .map_err(|e| AppError::BadRequest(e.to_string()))?;

        let existing = self.get(id).await?;
        let slug = req
            .name
            .as_ref()
            .map(|n| slugify(n))
            .unwrap_or(existing.product.slug);

        self.repo
            .update(
                id,
                req.name.as_deref().unwrap_or(&existing.product.name),
                &slug,
                req.description.as_deref().unwrap_or(&existing.product.description),
                req.price.unwrap_or(existing.product.price),
                req.category_id.unwrap_or(existing.product.category_id),
                req.stock.unwrap_or(existing.product.stock),
                req.featured.unwrap_or(existing.product.featured),
                req.trending.unwrap_or(existing.product.trending),
                req.is_new.unwrap_or(existing.product.is_new),
            )
            .await
    }

    pub async fn delete(&self, id: Uuid) -> AppResult<()> {
        self.repo.delete(id).await
    }

    pub async fn related(&self, id: Uuid) -> AppResult<Vec<Product>> {
        let product = self.get(id).await?;
        self.repo
            .related(product.product.category_id, id, 4)
            .await
    }

    pub async fn record_view(&self, user_id: Uuid, product_id: Uuid) -> AppResult<()> {
        self.repo.record_view(user_id, product_id).await
    }

    pub async fn recently_viewed(&self, user_id: Uuid) -> AppResult<Vec<Product>> {
        self.repo.recently_viewed(user_id, 8).await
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
