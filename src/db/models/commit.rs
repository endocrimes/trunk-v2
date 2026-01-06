use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct Commit {
    pub id: i32,
    pub pod_version_id: i32,
    pub committer_id: i32,
    pub specification_data: String,
    pub sha: String,
    pub imported: Option<bool>,
    pub renamed_file_during_import: Option<bool>,
    pub deleted_file_during_import: Option<bool>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

impl Commit {
    /// Validate that SHA is 40 hex characters
    pub fn validate_sha(sha: &str) -> bool {
        sha.len() == 40 && sha.chars().all(|c| c.is_ascii_hexdigit())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_sha() {
        assert!(Commit::validate_sha("a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2"));
        assert!(!Commit::validate_sha("short"));
        assert!(!Commit::validate_sha("a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1bX")); // invalid hex
    }
}
