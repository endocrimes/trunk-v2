use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

/// Special email for unclaimed pods
pub const UNCLAIMED_OWNER_EMAIL: &str = "unclaimed-pods@cocoapods.org";

#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct Owner {
    pub id: i32,
    pub email: String,
    pub name: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
    pub is_verified: Option<bool>,
}

/// Public attributes exposed via API
#[derive(Debug, Serialize)]
pub struct OwnerPublicAttributes {
    pub email: String,
    pub name: String,
    pub created_at: Option<NaiveDateTime>,
}

impl From<&Owner> for OwnerPublicAttributes {
    fn from(owner: &Owner) -> Self {
        Self {
            email: owner.email.clone(),
            name: owner.name.clone(),
            created_at: owner.created_at,
        }
    }
}

impl Owner {
    /// Normalize an email address (lowercase, trim)
    pub fn normalize_email(email: &str) -> String {
        email.trim().to_lowercase()
    }

    /// Normalize a name (trim whitespace)
    pub fn normalize_name(name: &str) -> String {
        name.trim().to_string()
    }

    /// Check if this is the unclaimed owner
    pub fn is_unclaimed(&self) -> bool {
        self.email == UNCLAIMED_OWNER_EMAIL
    }
}
