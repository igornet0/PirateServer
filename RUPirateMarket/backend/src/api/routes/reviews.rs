use axum::{
    extract::{Path, State},
    routing::{delete, get, post},
    Json, Router,
};
use uuid::Uuid;

use crate::{
    api::{
        dto::review::CreateReviewRequest,
        middleware::{AdminUser, AuthUser},
    },
    domain::{Review, ReviewDetail},
    error::AppResult,
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/products/:product_id/reviews", get(list_reviews).post(create_review))
        .route("/reviews/:id", delete(delete_review))
}

#[utoipa::path(get, path = "/api/products/{product_id}/reviews", responses((status = 200, body = Vec<ReviewDetail>)), tag = "reviews")]
pub async fn list_reviews(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> AppResult<Json<Vec<ReviewDetail>>> {
    Ok(Json(state.review_service.list_for_product(product_id).await?))
}

#[utoipa::path(post, path = "/api/products/{product_id}/reviews", request_body = CreateReviewRequest, responses((status = 200, body = Review)), tag = "reviews")]
pub async fn create_review(
    State(state): State<AppState>,
    user: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(req): Json<CreateReviewRequest>,
) -> AppResult<Json<Review>> {
    Ok(Json(
        state
            .review_service
            .create(user.user_id, product_id, req)
            .await?,
    ))
}

pub async fn delete_review(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<Uuid>,
) -> AppResult<()> {
    state.review_service.delete(id).await
}
