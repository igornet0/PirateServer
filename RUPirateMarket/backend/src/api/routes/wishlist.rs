use axum::{
    extract::{Path, State},
    routing::{delete, get, post},
    Json, Router,
};
use uuid::Uuid;

use crate::{
    api::middleware::AuthUser,
    domain::WishlistItemDetail,
    error::AppResult,
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/wishlist", get(list_wishlist))
        .route("/wishlist/:product_id", post(add_wishlist).delete(remove_wishlist))
}

pub async fn list_wishlist(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<WishlistItemDetail>>> {
    Ok(Json(state.wishlist_service.list(user.user_id).await?))
}

pub async fn add_wishlist(
    State(state): State<AppState>,
    user: AuthUser,
    Path(product_id): Path<Uuid>,
) -> AppResult<()> {
    state.wishlist_service.add(user.user_id, product_id).await
}

pub async fn remove_wishlist(
    State(state): State<AppState>,
    user: AuthUser,
    Path(product_id): Path<Uuid>,
) -> AppResult<()> {
    state.wishlist_service.remove(user.user_id, product_id).await
}
