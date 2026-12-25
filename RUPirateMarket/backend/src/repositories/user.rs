use chrono::{DateTime, Utc};
use sqlx::FromRow;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    domain::{User, UserPublic},
    error::{AppError, AppResult},
};

#[derive(Clone)]
pub struct UserRepository {
    pool: PgPool,
}

#[derive(Debug, FromRow)]
struct UserRow {
    id: Uuid,
    email: String,
    name: String,
    role_id: i32,
    is_active: bool,
    is_creator: bool,
    bio: Option<String>,
    avatar_url: Option<String>,
    wallet_address: Option<String>,
    created_at: DateTime<Utc>,
    role_name: String,
}

impl From<UserRow> for UserPublic {
    fn from(row: UserRow) -> Self {
        Self {
            id: row.id,
            email: row.email,
            name: row.name,
            role: row.role_name,
            is_active: row.is_active,
            is_creator: row.is_creator,
            bio: row.bio,
            avatar_url: row.avatar_url,
            wallet_address: row.wallet_address,
            created_at: row.created_at,
        }
    }
}

impl UserRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn list(&self) -> AppResult<Vec<UserPublic>> {
        let users = sqlx::query_as::<_, UserRow>(
            r#"
            SELECT u.id, u.email, u.name, u.role_id, u.is_active, u.is_creator,
                   u.bio, u.avatar_url, u.wallet_address, u.created_at, r.name as role_name
            FROM users u
            INNER JOIN roles r ON r.id = u.role_id
            ORDER BY u.created_at DESC
            "#,
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(users.into_iter().map(Into::into).collect())
    }

    pub async fn find_by_id(&self, id: Uuid) -> AppResult<Option<UserPublic>> {
        let row = sqlx::query_as::<_, UserRow>(
            r#"
            SELECT u.id, u.email, u.name, u.role_id, u.is_active, u.is_creator,
                   u.bio, u.avatar_url, u.wallet_address, u.created_at, r.name as role_name
            FROM users u
            INNER JOIN roles r ON r.id = u.role_id
            WHERE u.id = $1
            "#,
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.map(Into::into))
    }

    pub async fn update(
        &self,
        id: Uuid,
        name: &str,
        is_active: bool,
        role_id: i32,
    ) -> AppResult<UserPublic> {
        let user = sqlx::query_as::<_, User>(
            r#"
            UPDATE users SET name = $2, is_active = $3, role_id = $4, updated_at = NOW()
            WHERE id = $1
            RETURNING *
            "#,
        )
        .bind(id)
        .bind(name)
        .bind(is_active)
        .bind(role_id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("User not found".into()))?;

        let role: String = sqlx::query_scalar("SELECT name FROM roles WHERE id = $1")
            .bind(user.role_id)
            .fetch_one(&self.pool)
            .await?;

        Ok(UserPublic::from_user(user, &role))
    }

    pub async fn delete(&self, id: Uuid) -> AppResult<()> {
        let result = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        if result.rows_affected() == 0 {
            return Err(AppError::NotFound("User not found".into()));
        }
        Ok(())
    }

    pub async fn count(&self) -> AppResult<i64> {
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
            .fetch_one(&self.pool)
            .await?;
        Ok(count)
    }
}
