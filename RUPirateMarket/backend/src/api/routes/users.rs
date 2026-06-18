use axum::{
    extract::{Path, State},
    routing::{delete, get, put},
    Json, Router,
};
use uuid::Uuid;

use crate::{
    api::{
        dto::user::UpdateUserRequest,
        middleware::{AdminUser, AuthUser},
    },
    domain::UserPublic,
    error::AppResult,
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/users", get(list_users))
        .route("/users/me", get(get_me))
        .route("/users/:id", get(get_user).put(update_user).delete(delete_user))
}

#[utoipa::path(get, path = "/api/users", responses((status = 200, body = Vec<UserPublic>)), tag = "users")]
pub async fn list_users(
    State(state): State<AppState>,
    _admin: AdminUser,
) -> AppResult<Json<Vec<UserPublic>>> {
    Ok(Json(state.user_service.list().await?))
}

pub async fn get_me(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<UserPublic>> {
    Ok(Json(state.user_service.get(user.user_id).await?))
}

#[utoipa::path(get, path = "/api/users/{id}", responses((status = 200, body = UserPublic)), tag = "users")]
pub async fn get_user(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<UserPublic>> {
    Ok(Json(state.user_service.get(id).await?))
}

#[utoipa::path(put, path = "/api/users/{id}", request_body = UpdateUserRequest, responses((status = 200, body = UserPublic)), tag = "users")]
pub async fn update_user(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateUserRequest>,
) -> AppResult<Json<UserPublic>> {
    Ok(Json(state.user_service.update(id, req).await?))
}

#[utoipa::path(delete, path = "/api/users/{id}", responses((status = 204)), tag = "users")]
pub async fn delete_user(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<Uuid>,
) -> AppResult<()> {
    state.user_service.delete(id).await
}
