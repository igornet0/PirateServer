use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use chrono::Utc;
use jsonwebtoken::{encode, EncodingKey, Header};
use uuid::Uuid;
use validator::Validate;

use crate::{
    api::dto::auth::{LoginRequest, RegisterRequest},
    config::Config,
    domain::{AuthResponse, Claims, UserPublic, DEMO_NOTICE},
    error::{AppError, AppResult},
    repositories::AuthRepository,
};

#[derive(Clone)]
pub struct AuthService {
    repo: AuthRepository,
    config: Config,
}

impl AuthService {
    pub fn new(repo: AuthRepository, config: Config) -> Self {
        Self { repo, config }
    }

    pub async fn register(&self, req: RegisterRequest) -> AppResult<AuthResponse> {
        req.validate()
            .map_err(|e| AppError::BadRequest(e.to_string()))?;

        if self.repo.find_by_email(&req.email).await?.is_some() {
            return Err(AppError::Conflict("Email already registered".into()));
        }

        let password_hash = hash_password(&req.password)?;
        let user = self
            .repo
            .create_user(&req.email, &password_hash, &req.name, 1)
            .await?;
        let role = self.repo.get_role_name(user.role_id).await?;
        let token = self.create_token(&user.id, &user.email, &role)?;
        self.repo
            .create_session(user.id, &token, self.config.jwt_expiry_hours)
            .await?;

        Ok(AuthResponse {
            token,
            user: UserPublic::from_user(user, &role),
            demo_notice: DEMO_NOTICE.into(),
        })
    }

    pub async fn login(&self, req: LoginRequest) -> AppResult<AuthResponse> {
        req.validate()
            .map_err(|e| AppError::BadRequest(e.to_string()))?;

        let user = self
            .repo
            .find_by_email(&req.email)
            .await?
            .ok_or_else(|| AppError::Unauthorized("Invalid credentials".into()))?;

        if !user.is_active {
            return Err(AppError::Forbidden("Account is disabled".into()));
        }

        verify_password(&req.password, &user.password_hash)?;

        let role = self.repo.get_role_name(user.role_id).await?;
        let token = self.create_token(&user.id, &user.email, &role)?;
        self.repo
            .create_session(user.id, &token, self.config.jwt_expiry_hours)
            .await?;

        Ok(AuthResponse {
            token,
            user: UserPublic::from_user(user, &role),
            demo_notice: DEMO_NOTICE.into(),
        })
    }

    pub async fn logout(&self, token: &str) -> AppResult<()> {
        self.repo.delete_session(token).await
    }

    pub async fn validate_token(&self, token: &str) -> AppResult<Claims> {
        if !self.repo.session_exists(token).await? {
            return Err(AppError::Unauthorized("Session expired".into()));
        }

        let token_data = jsonwebtoken::decode::<Claims>(
            token,
            &jsonwebtoken::DecodingKey::from_secret(self.config.jwt_secret.as_bytes()),
            &jsonwebtoken::Validation::default(),
        )?;

        Ok(token_data.claims)
    }

    fn create_token(&self, user_id: &Uuid, email: &str, role: &str) -> AppResult<String> {
        let now = Utc::now().timestamp() as usize;
        let exp = now + (self.config.jwt_expiry_hours as usize * 3600);
        let claims = Claims {
            sub: user_id.to_string(),
            email: email.to_string(),
            role: role.to_string(),
            exp,
            iat: now,
        };
        let token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(self.config.jwt_secret.as_bytes()),
        )?;
        Ok(token)
    }
}

pub fn hash_password(password: &str) -> AppResult<String> {
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    let hash = argon2
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| AppError::Internal(e.to_string()))?
        .to_string();
    Ok(hash)
}

pub fn verify_password(password: &str, hash: &str) -> AppResult<()> {
    let parsed = PasswordHash::new(hash).map_err(|e| AppError::Internal(e.to_string()))?;
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .map_err(|_| AppError::Unauthorized("Invalid credentials".into()))
}
