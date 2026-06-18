use axum::{extract::State, routing::get, Json, Router};

use crate::{
    domain::HomeStats,
    error::AppResult,
    repositories::ProductRepository,
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new().route("/home/stats", get(home_stats))
}

#[utoipa::path(get, path = "/api/home/stats", responses((status = 200, body = HomeStats)), tag = "home")]
pub async fn home_stats(State(state): State<AppState>) -> AppResult<Json<HomeStats>> {
    let repo = ProductRepository::new(state.pool.clone());
    Ok(Json(repo.home_stats().await?))
}
