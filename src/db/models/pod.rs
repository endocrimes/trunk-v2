use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct Pod {
    pub id: i32,
    pub name: String,
    pub normalized_name: Option<String>,
    pub deleted: Option<bool>,
    pub created_at: NaiveDateTime,
    pub updated_at: Option<NaiveDateTime>,
}

/// Public attributes exposed via API
#[derive(Debug, Serialize)]
pub struct PodPublicAttributes {
    pub name: String,
    pub created_at: NaiveDateTime,
    pub updated_at: Option<NaiveDateTime>,
}

impl From<&Pod> for PodPublicAttributes {
    fn from(pod: &Pod) -> Self {
        Self {
            name: pod.name.clone(),
            created_at: pod.created_at,
            updated_at: pod.updated_at,
        }
    }
}

impl Pod {
    /// Check if pod is deleted (handles nullable column)
    pub fn is_deleted(&self) -> bool {
        self.deleted.unwrap_or(false)
    }
}

impl Pod {
    /// Normalize a pod name for case-insensitive comparison
    pub fn normalize_name(name: &str) -> String {
        name.to_lowercase()
    }
}
