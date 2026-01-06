use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Info,
    Warning,
    Error,
}

impl std::fmt::Display for LogLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LogLevel::Info => write!(f, "info"),
            LogLevel::Warning => write!(f, "warning"),
            LogLevel::Error => write!(f, "error"),
        }
    }
}

impl std::str::FromStr for LogLevel {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "info" => Ok(LogLevel::Info),
            "warning" => Ok(LogLevel::Warning),
            "error" => Ok(LogLevel::Error),
            _ => Err(format!("Invalid log level: {}", s)),
        }
    }
}

#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct LogMessage {
    pub id: i32,
    pub pod_version_id: Option<i32>,
    pub owner_id: Option<i32>,
    pub level: String,
    pub message: String,
    pub data: Option<String>,
    pub reference: Option<String>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

/// Public attributes for API response
#[derive(Debug, Serialize)]
pub struct LogMessagePublicAttributes {
    pub created_at: Option<NaiveDateTime>,
    pub reference: Option<String>,
    pub level: String,
    pub message: String,
}

impl From<&LogMessage> for LogMessagePublicAttributes {
    fn from(log: &LogMessage) -> Self {
        Self {
            created_at: log.created_at,
            reference: log.reference.clone(),
            level: log.level.clone(),
            message: log.message.clone(),
        }
    }
}
