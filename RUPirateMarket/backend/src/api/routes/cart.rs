use axum::{
    extract::{Path, State},
    routing::{delete, get, post, put},
    Json, Router,
};
use uuid::Uuid;

use crate::{
    api::{
        dto::cart::{AddToCartRequest, UpdateCartItemRequest},
        middleware::AuthUser,
    },
    domain::CartItemDetail,
    error::AppResult,
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/cart", get(list_cart))
        .route("/cart/items", post(add_to_cart))
        .route("/cart/items/:id", put(update_cart_item).delete(remove_cart_item))
}

#[utoipa::path(get, path = "/api/cart", responses((status = 200, body = Vec<CartItemDetail>)), tag = "cart")]
pub async fn list_cart(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<CartItemDetail>>> {
    Ok(Json(state.cart_service.list(user.user_id).await?))
}

#[utoipa::path(post, path = "/api/cart/items", request_body = AddToCartRequest, responses((status = 204)), tag = "cart")]
pub async fn add_to_cart(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<AddToCartRequest>,
) -> AppResult<()> {
    state.cart_service.add(user.user_id, req).await
}

pub async fn update_cart_item(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateCartItemRequest>,
) -> AppResult<()> {
    state.cart_service.update(user.user_id, id, req).await
}

pub async fn remove_cart_item(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<()> {
    state.cart_service.remove(user.user_id, id).await
}
