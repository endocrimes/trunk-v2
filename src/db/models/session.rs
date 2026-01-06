use chrono::{Duration, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

/// Token length in bytes (32 hex chars = 16 bytes)
pub const TOKEN_LENGTH: usize = 16;

/// Session validity duration in days
pub const VALIDITY_DAYS: i64 = 128;

#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct Session {
    pub id: i32,
    pub owner_id: i32,
    pub token: String,
    pub verification_token: Option<String>,
    pub verified: bool,
    pub valid_until: NaiveDateTime,
    pub created_from_ip: String,
    pub description: Option<String>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

/// Public attributes exposed via API (without sensitive token)
#[derive(Debug, Serialize)]
pub struct SessionPublicAttributes {
    pub created_at: Option<NaiveDateTime>,
    pub valid_until: NaiveDateTime,
    pub verified: bool,
    pub created_from_ip: String,
    pub description: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub current: bool,
}

/// Response when creating a new session (includes token)
#[derive(Debug, Serialize)]
pub struct SessionCreateResponse {
    pub created_at: Option<NaiveDateTime>,
    pub valid_until: NaiveDateTime,
    pub verified: bool,
    pub created_from_ip: String,
    pub description: Option<String>,
    pub token: String,
}

impl Session {
    /// Check if session is currently valid (not expired)
    pub fn is_valid(&self) -> bool {
        self.valid_until > Utc::now().naive_utc()
    }

    /// Check if session is active (verified AND not expired)
    pub fn is_active(&self) -> bool {
        self.verified && self.is_valid()
    }

    /// Calculate new valid_until for session prolongation
    pub fn prolonged_valid_until() -> NaiveDateTime {
        (Utc::now() + Duration::days(VALIDITY_DAYS)).naive_utc()
    }

    /// Generate a new random token (32 hex characters)
    pub fn generate_token() -> String {
        use rand::Rng;
        let bytes: [u8; TOKEN_LENGTH] = rand::rng().random();
        hex::encode(bytes)
    }

    pub fn to_public_attributes(&self, is_current: bool) -> SessionPublicAttributes {
        SessionPublicAttributes {
            created_at: self.created_at,
            valid_until: self.valid_until,
            verified: self.verified,
            created_from_ip: self.created_from_ip.clone(),
            description: self.description.clone(),
            current: is_current,
        }
    }

    pub fn to_create_response(&self) -> SessionCreateResponse {
        SessionCreateResponse {
            created_at: self.created_at,
            valid_until: self.valid_until,
            verified: self.verified,
            created_from_ip: self.created_from_ip.clone(),
            description: self.description.clone(),
            token: self.token.clone(),
        }
    }
}
