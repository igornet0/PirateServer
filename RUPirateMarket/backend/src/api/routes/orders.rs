use axum::{
    extract::{Path, State},
    routing::{delete, get, post, put},
    Json, Router,
};
use uuid::Uuid;

use crate::{
    api::{
        dto::order::{CheckoutRequest, UpdateOrderStatusRequest},
        middleware::{AdminUser, AuthUser},
    },
    domain::{Order, OrderDetail, DEMO_NOTICE},
    error::AppResult,
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/orders", get(list_orders))
        .route("/orders/checkout", post(checkout))
        .route("/orders/:id", get(get_order).delete(delete_order))
        .route("/orders/:id/status", put(update_order_status))
}

#[utoipa::path(get, path = "/api/orders", responses((status = 200, body = Vec<Order>)), tag = "orders")]
pub async fn list_orders(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<Order>>> {
    if user.role == "admin" {
        Ok(Json(state.order_service.list_all().await?))
    } else {
        Ok(Json(state.order_service.list_for_user(user.user_id).await?))
    }
}

#[utoipa::path(get, path = "/api/orders/{id}", responses((status = 200, body = OrderDetail)), tag = "orders")]
pub async fn get_order(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<OrderDetail>> {
    let order = state.order_service.get(id).await?;
    if user.role != "admin" && order.order.user_id != user.user_id {
        return Err(crate::error::AppError::Forbidden("Access denied".into()));
    }
    Ok(Json(order))
}

#[utoipa::path(post, path = "/api/orders/checkout", request_body = CheckoutRequest, responses((status = 200, body = OrderDetail)), tag = "orders")]
pub async fn checkout(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<CheckoutRequest>,
) -> AppResult<Json<OrderDetail>> {
    let order = state.order_service.checkout(user.user_id, req).await?;
    let _ = state
        .notification_service
        .create(
            user.user_id,
            "Demo Order Placed",
            &format!("Your demo order #{} was created. {DEMO_NOTICE}", order.order.id),
        )
        .await;
    Ok(Json(order))
}

#[utoipa::path(put, path = "/api/orders/{id}/status", request_body = UpdateOrderStatusRequest, responses((status = 200, body = Order)), tag = "orders")]
pub async fn update_order_status(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateOrderStatusRequest>,
) -> AppResult<Json<Order>> {
    Ok(Json(state.order_service.update_status(id, req).await?))
}

#[utoipa::path(delete, path = "/api/orders/{id}", responses((status = 204)), tag = "orders")]
pub async fn delete_order(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<Uuid>,
) -> AppResult<()> {
    state.order_service.delete(id).await
}
