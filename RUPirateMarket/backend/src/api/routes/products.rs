use axum::{
    extract::{Path, Query, State},
    routing::{delete, get, post, put},
    Json, Router,
};
use uuid::Uuid;

use crate::{
    api::{
        dto::product::{CreateProductRequest, ProductListQuery, UpdateProductRequest},
        middleware::{AdminUser, AuthUser, OptionalUser},
    },
    domain::{PaginatedResponse, Product, ProductDetail},
    error::AppResult,
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/products", get(list_products).post(create_product))
        .route(
            "/products/:id",
            get(get_product).put(update_product).delete(delete_product),
        )
        .route("/products/:id/related", get(related_products))
        .route("/products/recently-viewed", get(recently_viewed))
}

#[utoipa::path(
    get,
    path = "/api/products",
    params(ProductListQuery),
    responses((status = 200, body = PaginatedResponse<Product>)),
    tag = "products"
)]
pub async fn list_products(
    State(state): State<AppState>,
    Query(query): Query<ProductListQuery>,
) -> AppResult<Json<PaginatedResponse<Product>>> {
    Ok(Json(state.product_service.list(query).await?))
}

#[utoipa::path(
    get,
    path = "/api/products/{id}",
    params(("id" = Uuid, Path, description = "Product ID")),
    responses((status = 200, body = ProductDetail)),
    tag = "products"
)]
pub async fn get_product(
    State(state): State<AppState>,
    opt: OptionalUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<ProductDetail>> {
    if let Some(user) = opt.0 {
        let _ = state.product_service.record_view(user.user_id, id).await;
    }
    Ok(Json(state.product_service.get(id).await?))
}

#[utoipa::path(
    post,
    path = "/api/products",
    request_body = CreateProductRequest,
    responses((status = 200, body = ProductDetail)),
    tag = "products"
)]
pub async fn create_product(
    State(state): State<AppState>,
    _admin: AdminUser,
    Json(req): Json<CreateProductRequest>,
) -> AppResult<Json<ProductDetail>> {
    Ok(Json(state.product_service.create(req).await?))
}

#[utoipa::path(
    put,
    path = "/api/products/{id}",
    params(("id" = Uuid, Path, description = "Product ID")),
    request_body = UpdateProductRequest,
    responses((status = 200, body = ProductDetail)),
    tag = "products"
)]
pub async fn update_product(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateProductRequest>,
) -> AppResult<Json<ProductDetail>> {
    Ok(Json(state.product_service.update(id, req).await?))
}

#[utoipa::path(
    delete,
    path = "/api/products/{id}",
    params(("id" = Uuid, Path, description = "Product ID")),
    responses((status = 204)),
    tag = "products"
)]
pub async fn delete_product(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<Uuid>,
) -> AppResult<()> {
    state.product_service.delete(id).await
}

pub async fn related_products(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Vec<Product>>> {
    Ok(Json(state.product_service.related(id).await?))
}

pub async fn recently_viewed(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<Product>>> {
    Ok(Json(state.product_service.recently_viewed(user.user_id).await?))
}
