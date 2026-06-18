pub mod dto;
pub mod middleware;
pub mod routes;

use axum::{
    http::{header, HeaderValue, Method},
    routing::get,
    Router,
};
use tower_http::{
    cors::{Any, CorsLayer},
    limit::RequestBodyLimitLayer,
    set_header::SetResponseHeaderLayer,
    trace::TraceLayer,
};
use utoipa::OpenApi;

use crate::state::AppState;

#[derive(OpenApi)]
#[openapi(
    paths(
        routes::auth::register,
        routes::auth::login,
        routes::auth::logout,
        routes::products::list_products,
        routes::products::get_product,
        routes::products::create_product,
        routes::products::update_product,
        routes::products::delete_product,
        routes::categories::list_categories,
        routes::categories::get_category,
        routes::categories::create_category,
        routes::categories::update_category,
        routes::categories::delete_category,
        routes::orders::list_orders,
        routes::orders::get_order,
        routes::orders::checkout,
        routes::orders::update_order_status,
        routes::orders::delete_order,
        routes::users::list_users,
        routes::users::get_user,
        routes::users::update_user,
        routes::users::delete_user,
        routes::admin::dashboard_stats,
        routes::cart::list_cart,
        routes::cart::add_to_cart,
        routes::reviews::list_reviews,
        routes::reviews::create_review,
        routes::home::home_stats,
    ),
    components(schemas(
        crate::domain::UserPublic,
        crate::domain::AuthResponse,
        crate::domain::Product,
        crate::domain::ProductDetail,
        crate::domain::Category,
        crate::domain::Order,
        crate::domain::OrderDetail,
        crate::domain::DashboardStats,
        crate::domain::CartItemDetail,
        crate::domain::ReviewDetail,
        crate::domain::HomeStats,
        crate::domain::PaginatedResponse<crate::domain::Product>,
        dto::auth::RegisterRequest,
        dto::auth::LoginRequest,
        dto::product::CreateProductRequest,
        dto::product::UpdateProductRequest,
        dto::category::CreateCategoryRequest,
        dto::category::UpdateCategoryRequest,
        dto::order::CheckoutRequest,
        dto::order::UpdateOrderStatusRequest,
        dto::cart::AddToCartRequest,
        dto::review::CreateReviewRequest,
        dto::user::UpdateUserRequest,
    )),
    tags(
        (name = "auth", description = "Authentication endpoints"),
        (name = "products", description = "Product catalog"),
        (name = "categories", description = "Category management"),
        (name = "orders", description = "Order management"),
        (name = "users", description = "User management"),
        (name = "admin", description = "Admin dashboard"),
        (name = "cart", description = "Shopping cart"),
        (name = "reviews", description = "Product reviews"),
        (name = "home", description = "Home page data"),
    ),
    info(
        title = "TGMarket API",
        description = "DEMO VERSION — All products, prices, orders, users, and payment transactions are fictional.",
        version = "0.1.0"
    )
)]
struct ApiDoc;

pub fn create_router(state: AppState) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(state.config.cors_origin.parse::<HeaderValue>().unwrap_or(HeaderValue::from_static("*")))
        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE, Method::OPTIONS])
        .allow_headers(Any);

    let security_headers = Router::new()
        .merge(routes::api_routes())
        .layer(SetResponseHeaderLayer::overriding(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::X_FRAME_OPTIONS,
            HeaderValue::from_static("DENY"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::REFERRER_POLICY,
            HeaderValue::from_static("strict-origin-when-cross-origin"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::HeaderName::from_static("x-demo-notice"),
            HeaderValue::from_static("DEMO VERSION - Fictional data only"),
        ));

    Router::new()
        .route(
            "/api-docs/openapi.json",
            get(|| async { axum::Json(ApiDoc::openapi()) }),
        )
        .route("/health", get(|| async { "OK" }))
        .merge(security_headers)
        .layer(TraceLayer::new_for_http())
        .layer(RequestBodyLimitLayer::new(2 * 1024 * 1024))
        .layer(cors)
        .with_state(state)
}
