use axum::{
    extract::{Path, State},
    routing::{get, post},
    Json, Router,
};
use uuid::Uuid;

use crate::{
    api::middleware::AuthUser,
    domain::Notification,
    error::AppResult,
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/notifications", get(list_notifications))
        .route("/notifications/:id/read", post(mark_read))
        .route("/notifications/read-all", post(mark_all_read))
}

pub async fn list_notifications(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<Notification>>> {
    Ok(Json(state.notification_service.list(user.user_id).await?))
}

pub async fn mark_read(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<()> {
    state.notification_service.mark_read(user.user_id, id).await
}

pub async fn mark_all_read(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<()> {
    state.notification_service.mark_all_read(user.user_id).await
}
