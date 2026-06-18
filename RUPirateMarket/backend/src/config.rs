use std::env;

#[derive(Clone, Debug)]
pub struct Config {
    pub database_url: String,
    pub jwt_secret: String,
    pub jwt_expiry_hours: i64,
    pub port: u16,
    pub cors_origin: String,
    pub csrf_secret: String,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        Ok(Self {
            database_url: env::var("DATABASE_URL")
                .unwrap_or_else(|_| "postgres://tgmarket:tgmarket@localhost:5432/tgmarket".into()),
            jwt_secret: env::var("JWT_SECRET")
                .unwrap_or_else(|_| "demo-jwt-secret-change-in-production".into()),
            jwt_expiry_hours: env::var("JWT_EXPIRY_HOURS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(24),
            port: env::var("PORT")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(8080),
            cors_origin: env::var("CORS_ORIGIN").unwrap_or_else(|_| "http://localhost:5173".into()),
            csrf_secret: env::var("CSRF_SECRET")
                .unwrap_or_else(|_| "demo-csrf-secret-change-in-production".into()),
        })
    }
}
