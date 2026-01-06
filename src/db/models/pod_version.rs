use chrono::{NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

/// Cutoff date for sharded spec paths
const SHARDING_CUTOFF: &str = "2016-11-11";

#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct PodVersion {
    pub id: i32,
    pub pod_id: i32,
    pub name: String,
    pub deleted: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

/// Public attributes exposed via API
#[derive(Debug, Serialize)]
pub struct PodVersionPublicAttributes {
    pub name: String,
    pub created_at: Option<NaiveDateTime>,
}

impl From<&PodVersion> for PodVersionPublicAttributes {
    fn from(version: &PodVersion) -> Self {
        Self {
            name: version.name.clone(),
            created_at: version.created_at,
        }
    }
}

impl PodVersion {
    /// Calculate the destination path in the specs repo for this version
    pub fn destination_path(&self, pod_name: &str, pod_created_at: NaiveDateTime) -> String {
        let cutoff = NaiveDate::parse_from_str(SHARDING_CUTOFF, "%Y-%m-%d")
            .expect("Invalid cutoff date");

        if pod_created_at.date() < cutoff {
            // Old format: Specs/{name}/{version}/{name}.podspec.json
            format!("Specs/{}/{}/{}.podspec.json", pod_name, self.name, pod_name)
        } else {
            // New sharded format: Specs/{shard1}/{shard2}/{shard3}/{name}/{version}/{name}.podspec.json
            let shards = Self::compute_shards(pod_name);
            format!(
                "Specs/{}/{}/{}/{}/{}/{}.podspec.json",
                shards.0, shards.1, shards.2, pod_name, self.name, pod_name
            )
        }
    }

    /// Compute shard directories from pod name (MD5-based)
    fn compute_shards(pod_name: &str) -> (String, String, String) {
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(pod_name.as_bytes());
        let result = hasher.finalize();
        let hex = hex::encode(result);

        (
            hex[0..1].to_string(),
            hex[1..2].to_string(),
            hex[2..3].to_string(),
        )
    }

    /// Get the raw GitHub URL for this version's podspec
    pub fn data_url(&self, pod_name: &str, pod_created_at: NaiveDateTime, repo: &str, sha: &str) -> String {
        let path = self.destination_path(pod_name, pod_created_at);
        format!("https://raw.githubusercontent.com/{}/{}/{}", repo, sha, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_destination_path_old_pod() {
        let version = PodVersion {
            id: 1,
            pod_id: 1,
            name: "1.0.0".to_string(),
            deleted: false,
            created_at: None,
            updated_at: None,
        };

        // Pod created before cutoff
        let old_date = NaiveDate::from_ymd_opt(2016, 1, 1)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap();

        let path = version.destination_path("AFNetworking", old_date);
        assert_eq!(path, "Specs/AFNetworking/1.0.0/AFNetworking.podspec.json");
    }

    #[test]
    fn test_destination_path_new_pod() {
        let version = PodVersion {
            id: 1,
            pod_id: 1,
            name: "1.0.0".to_string(),
            deleted: false,
            created_at: None,
            updated_at: None,
        };

        // Pod created after cutoff
        let new_date = NaiveDate::from_ymd_opt(2020, 1, 1)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap();

        let path = version.destination_path("AFNetworking", new_date);
        // Should have shard prefix
        assert!(path.starts_with("Specs/"));
        assert!(path.ends_with("/AFNetworking/1.0.0/AFNetworking.podspec.json"));
    }
}
