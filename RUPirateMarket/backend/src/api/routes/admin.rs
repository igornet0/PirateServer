use axum::{extract::State, routing::get, Json, Router};

use crate::{
    api::middleware::AdminUser,
    domain::DashboardStats,
    error::AppResult,
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new().route("/admin/dashboard", get(dashboard_stats))
}

#[utoipa::path(
    get,
    path = "/api/admin/dashboard",
    responses((status = 200, body = DashboardStats)),
    tag = "admin"
)]
pub async fn dashboard_stats(
    State(state): State<AppState>,
    _admin: AdminUser,
) -> AppResult<Json<DashboardStats>> {
    Ok(Json(state.order_service.dashboard_stats().await?))
}
