use sqlx::PgPool;

use crate::{
    services::hash_password,
    config::Config,
    repositories::{
        AuthRepository, CartRepository, CategoryRepository, NotificationRepository, OrderRepository,
        ProductRepository, ReviewRepository, UserRepository, WishlistRepository,
    },
    services::{
        AuthService, CartService, CategoryService, NotificationService, OrderService,
        ProductService, ReviewService, UserService, WishlistService,
    },
};

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Config,
    pub auth_service: AuthService,
    pub product_service: ProductService,
    pub category_service: CategoryService,
    pub cart_service: CartService,
    pub order_service: OrderService,
    pub user_service: UserService,
    pub review_service: ReviewService,
    pub wishlist_service: WishlistService,
    pub notification_service: NotificationService,
}

impl AppState {
    pub async fn new(config: &Config) -> anyhow::Result<Self> {
        let pool = PgPool::connect(&config.database_url).await?;
        sqlx::migrate!("./migrations").run(&pool).await?;
        seed_demo_passwords(&pool).await?;

        let auth_repo = AuthRepository::new(pool.clone());
        let product_repo = ProductRepository::new(pool.clone());
        let category_repo = CategoryRepository::new(pool.clone());
        let cart_repo = CartRepository::new(pool.clone());
        let order_repo = OrderRepository::new(pool.clone());
        let user_repo = UserRepository::new(pool.clone());
        let review_repo = ReviewRepository::new(pool.clone());
        let wishlist_repo = WishlistRepository::new(pool.clone());
        let notification_repo = NotificationRepository::new(pool.clone());

        Ok(Self {
            pool: pool.clone(),
            config: config.clone(),
            auth_service: AuthService::new(auth_repo, config.clone()),
            product_service: ProductService::new(product_repo),
            category_service: CategoryService::new(category_repo),
            cart_service: CartService::new(cart_repo.clone()),
            order_service: OrderService::new(order_repo, cart_repo),
            user_service: UserService::new(user_repo),
            review_service: ReviewService::new(review_repo),
            wishlist_service: WishlistService::new(wishlist_repo),
            notification_service: NotificationService::new(notification_repo),
        })
    }
}

async fn seed_demo_passwords(pool: &PgPool) -> anyhow::Result<()> {
    let hash = hash_password("DemoAdmin123!")?;
    sqlx::query(
        "UPDATE users SET password_hash = $1 WHERE email IN ('admin@tgmarket.demo', 'user@tgmarket.demo') AND password_hash LIKE '%placeholder%'",
    )
    .bind(&hash)
    .execute(pool)
    .await?;
    Ok(())
}
