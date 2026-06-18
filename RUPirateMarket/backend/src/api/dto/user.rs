use serde::Deserialize;
use utoipa::ToSchema;
use validator::Validate;

#[derive(Debug, Deserialize, Validate, ToSchema)]
pub struct UpdateUserRequest {
    #[validate(length(min = 2))]
    pub name: String,
    pub is_active: Option<bool>,
    pub role_id: Option<i32>,
}
