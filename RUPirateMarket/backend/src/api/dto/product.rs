use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;
use validator::Validate;

#[derive(Debug, Deserialize, IntoParams)]
pub struct ProductListQuery {
    pub search: Option<String>,
    pub category_id: Option<Uuid>,
    pub featured: Option<bool>,
    pub trending: Option<bool>,
    pub is_new: Option<bool>,
    pub sort: Option<String>,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct CreateProductRequest {
    #[validate(length(min = 2))]
    pub name: String,
    #[validate(length(min = 10))]
    pub description: String,
    pub price: Decimal,
    pub category_id: Uuid,
    pub stock: i32,
    pub featured: Option<bool>,
    pub trending: Option<bool>,
    pub is_new: Option<bool>,
    pub image_urls: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct UpdateProductRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub price: Option<Decimal>,
    pub category_id: Option<Uuid>,
    pub stock: Option<i32>,
    pub featured: Option<bool>,
    pub trending: Option<bool>,
    pub is_new: Option<bool>,
}
