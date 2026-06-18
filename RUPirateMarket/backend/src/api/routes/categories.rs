use axum::{
    extract::{Path, State},
    routing::{delete, get, post, put},
    Json, Router,
};
use uuid::Uuid;

use crate::{
    api::{
        dto::category::{CreateCategoryRequest, UpdateCategoryRequest},
        middleware::AdminUser,
    },
    domain::Category,
    error::AppResult,
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/categories", get(list_categories).post(create_category))
        .route(
            "/categories/:id",
            get(get_category).put(update_category).delete(delete_category),
        )
}

#[utoipa::path(get, path = "/api/categories", responses((status = 200, body = Vec<Category>)), tag = "categories")]
pub async fn list_categories(State(state): State<AppState>) -> AppResult<Json<Vec<Category>>> {
    Ok(Json(state.category_service.list().await?))
}

#[utoipa::path(get, path = "/api/categories/{id}", responses((status = 200, body = Category)), tag = "categories")]
pub async fn get_category(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Category>> {
    Ok(Json(state.category_service.get(id).await?))
}

#[utoipa::path(post, path = "/api/categories", request_body = CreateCategoryRequest, responses((status = 200, body = Category)), tag = "categories")]
pub async fn create_category(
    State(state): State<AppState>,
    _admin: AdminUser,
    Json(req): Json<CreateCategoryRequest>,
) -> AppResult<Json<Category>> {
    Ok(Json(state.category_service.create(req).await?))
}

#[utoipa::path(put, path = "/api/categories/{id}", request_body = UpdateCategoryRequest, responses((status = 200, body = Category)), tag = "categories")]
pub async fn update_category(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateCategoryRequest>,
) -> AppResult<Json<Category>> {
    Ok(Json(state.category_service.update(id, req).await?))
}

#[utoipa::path(delete, path = "/api/categories/{id}", responses((status = 204)), tag = "categories")]
pub async fn delete_category(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<Uuid>,
) -> AppResult<()> {
    state.category_service.delete(id).await
}
