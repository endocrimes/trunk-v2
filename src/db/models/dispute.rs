use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct Dispute {
    pub id: i32,
    pub claimer_id: i32,
    pub message: String,
    pub settled: Option<bool>,
    pub created_at: NaiveDateTime,
    pub updated_at: Option<NaiveDateTime>,
}

/// Dispute with associated claimer info for display
#[derive(Debug, Clone, FromRow, Serialize)]
pub struct DisputeWithClaimer {
    pub id: i32,
    pub claimer_email: String,
    pub claimer_name: String,
    pub message: String,
    pub settled: Option<bool>,
    pub created_at: NaiveDateTime,
}
