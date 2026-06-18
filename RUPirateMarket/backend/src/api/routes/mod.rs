pub mod admin;
pub mod auth;
pub mod cart;
pub mod categories;
pub mod home;
pub mod notifications;
pub mod orders;
pub mod products;
pub mod reviews;
pub mod users;
pub mod wishlist;

use axum::Router;
use tower::ServiceBuilder;

use crate::{
    api::middleware::rate_limit::{rate_limit_middleware, RateLimiter},
    state::AppState,
};

pub fn api_routes() -> Router<AppState> {
    let rate_limiter = RateLimiter::new(100, 60);

    Router::new()
        .nest("/api", api_router())
        .layer(
            ServiceBuilder::new()
                .layer(axum::middleware::from_fn_with_state(rate_limiter, rate_limit_middleware)),
        )
}

fn api_router() -> Router<AppState> {
    Router::new()
        .merge(auth::routes())
        .merge(products::routes())
        .merge(categories::routes())
        .merge(orders::routes())
        .merge(users::routes())
        .merge(admin::routes())
        .merge(cart::routes())
        .merge(reviews::routes())
        .merge(wishlist::routes())
        .merge(notifications::routes())
        .merge(home::routes())
}
