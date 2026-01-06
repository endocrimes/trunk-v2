use sqlx::PgPool;

use crate::db::models::{Commit, LogLevel, Owner, Pod, PodVersion};
use crate::db::queries;
use crate::error::ApiError;
use crate::services::github::{GitHubClient, GitHubResult};

/// Result of a successful push operation
pub struct PushResult {
    pub pod: Pod,
    pub version: PodVersion,
    pub commit: Commit,
    pub commit_url: String,
    pub is_new_pod: bool,
}

/// Error types specific to push operations
#[derive(Debug)]
pub enum PushError {
    /// Version already published
    AlreadyPublished { pod_name: String, version: String },
    /// Not authorized to push
    NotAuthorized,
    /// Invalid specification
    InvalidSpec(String),
    /// GitHub API error
    GitHubError(String),
    /// Database error
    DatabaseError(String),
}

impl From<PushError> for ApiError {
    fn from(err: PushError) -> Self {
        match err {
            PushError::AlreadyPublished { pod_name, version } => {
                ApiError::Conflict(format!("{}@{} has already been published.", pod_name, version))
            }
            PushError::NotAuthorized => {
                ApiError::Forbidden("You are not allowed to push to this pod.".into())
            }
            PushError::InvalidSpec(msg) => ApiError::UnprocessableEntity(msg),
            PushError::GitHubError(msg) => ApiError::Internal(format!("GitHub error: {}", msg)),
            PushError::DatabaseError(msg) => ApiError::Internal(format!("Database error: {}", msg)),
        }
    }
}

/// Execute a pod push operation
pub async fn execute(
    pool: &PgPool,
    github: &GitHubClient,
    owner: &Owner,
    spec_name: &str,
    spec_version: &str,
    spec_json: &serde_json::Value,
) -> Result<PushResult, PushError> {
    // 1. Find or create pod
    let (pod, is_new_pod) = find_or_create_pod(pool, spec_name, owner.id).await?;

    // 2. Verify ownership (unless new pod)
    if !is_new_pod {
        let is_owner = queries::pods::is_owner(pool, pod.id, owner.id)
            .await
            .map_err(|e| PushError::DatabaseError(e.to_string()))?;
        if !is_owner {
            return Err(PushError::NotAuthorized);
        }
    }

    // 3. Check if version already published
    if let Some(existing) = queries::versions::find_by_pod_and_name(pool, pod.id, spec_version)
        .await
        .map_err(|e| PushError::DatabaseError(e.to_string()))?
    {
        let is_published = queries::versions::is_published(pool, existing.id)
            .await
            .map_err(|e| PushError::DatabaseError(e.to_string()))?;
        if is_published {
            return Err(PushError::AlreadyPublished {
                pod_name: spec_name.to_string(),
                version: spec_version.to_string(),
            });
        }
    }

    // 4. Create or get version
    let version = match queries::versions::find_by_pod_and_name(pool, pod.id, spec_version)
        .await
        .map_err(|e| PushError::DatabaseError(e.to_string()))?
    {
        Some(v) => v,
        None => queries::versions::create(pool, pod.id, spec_version)
            .await
            .map_err(|e| PushError::DatabaseError(e.to_string()))?,
    };

    // 5. Calculate destination path
    let destination_path = version.destination_path(spec_name, pod.created_at);

    // 6. Format spec JSON with pretty printing
    let spec_content = serde_json::to_string_pretty(spec_json)
        .map_err(|e| PushError::InvalidSpec(format!("Failed to serialize spec: {}", e)))?;

    // 7. Check if file exists (for update)
    let existing_sha = github.get_file_sha(&destination_path).await;

    // 8. Commit message
    let commit_message = if is_new_pod {
        format!("[Add] {} ({})", spec_name, spec_version)
    } else {
        format!("[Update] {} ({})", spec_name, spec_version)
    };

    // 9. Push to GitHub
    let github_result = github
        .create_or_update_file(
            &destination_path,
            &spec_content,
            &commit_message,
            &owner.name,
            &owner.email,
            existing_sha,
        )
        .await;

    let commit_sha = match github_result {
        GitHubResult::Success(response) => response.commit.sha,
        GitHubResult::FailedOnOurSide { status, body } => {
            return Err(PushError::GitHubError(format!(
                "Request failed ({}): {}",
                status, body
            )));
        }
        GitHubResult::FailedOnTheirSide { status, body } => {
            return Err(PushError::GitHubError(format!(
                "GitHub server error ({}): {}",
                status, body
            )));
        }
        GitHubResult::Timeout(msg) => {
            return Err(PushError::GitHubError(format!("Request timed out: {}", msg)));
        }
    };

    // 10. Create commit record
    let commit = queries::commits::create(pool, version.id, owner.id, &spec_content, &commit_sha)
        .await
        .map_err(|e| PushError::DatabaseError(e.to_string()))?;

    // 11. Create log message
    let _ = queries::log_messages::create(
        pool,
        Some(version.id),
        Some(owner.id),
        LogLevel::Info,
        &format!("Push by {}", owner.email),
        None,
        Some(&format!("commit:{}", commit.id)),
    )
    .await;

    // 12. Build commit URL
    let commit_url = format!(
        "https://github.com/{}/commit/{}",
        std::env::var("GH_REPO").unwrap_or_else(|_| "CocoaPods/Specs".to_string()),
        commit_sha
    );

    Ok(PushResult {
        pod,
        version,
        commit,
        commit_url,
        is_new_pod,
    })
}

async fn find_or_create_pod(
    pool: &PgPool,
    name: &str,
    owner_id: i32,
) -> Result<(Pod, bool), PushError> {
    match queries::pods::find_by_name(pool, name, true)
        .await
        .map_err(|e| PushError::DatabaseError(e.to_string()))?
    {
        Some(pod) => Ok((pod, false)),
        None => {
            // Create new pod
            let pod = queries::pods::create(pool, name)
                .await
                .map_err(|e| PushError::DatabaseError(e.to_string()))?;

            // Add owner
            queries::pods::add_owner(pool, pod.id, owner_id)
                .await
                .map_err(|e| PushError::DatabaseError(e.to_string()))?;

            Ok((pod, true))
        }
    }
}

/// Deprecate a pod by updating all its published versions
pub async fn deprecate(
    pool: &PgPool,
    github: &GitHubClient,
    owner: &Owner,
    pod: &Pod,
    in_favor_of: Option<&str>,
) -> Result<Vec<String>, PushError> {
    let versions = queries::versions::published_for_pod(pool, pod.id)
        .await
        .map_err(|e| PushError::DatabaseError(e.to_string()))?;

    let mut updated_versions = Vec::new();

    for version in versions {
        // Get the latest commit to find current spec
        let commit = match queries::commits::latest_for_version(pool, version.id)
            .await
            .map_err(|e| PushError::DatabaseError(e.to_string()))?
        {
            Some(c) => c,
            None => continue, // Skip versions without commits
        };

        // Parse existing spec
        let mut spec: serde_json::Value = serde_json::from_str(&commit.specification_data)
            .map_err(|e| PushError::InvalidSpec(format!("Failed to parse spec: {}", e)))?;

        // Add deprecation fields
        spec["deprecated"] = serde_json::Value::Bool(true);
        if let Some(favor) = in_favor_of {
            spec["deprecated_in_favor_of"] = serde_json::Value::String(favor.to_string());
        }

        // Calculate destination path
        let destination_path = version.destination_path(&pod.name, pod.created_at);

        // Format spec JSON
        let spec_content = serde_json::to_string_pretty(&spec)
            .map_err(|e| PushError::InvalidSpec(format!("Failed to serialize spec: {}", e)))?;

        // Get existing file SHA
        let existing_sha = github.get_file_sha(&destination_path).await;

        // Commit message
        let commit_message = match in_favor_of {
            Some(favor) => format!("[Deprecate] {} in favor of {}", pod.name, favor),
            None => format!("[Deprecate] {}", pod.name),
        };

        // Push to GitHub
        let github_result = github
            .create_or_update_file(
                &destination_path,
                &spec_content,
                &commit_message,
                &owner.name,
                &owner.email,
                existing_sha,
            )
            .await;

        let commit_sha = match github_result {
            GitHubResult::Success(response) => response.commit.sha,
            GitHubResult::FailedOnOurSide { status, body } => {
                return Err(PushError::GitHubError(format!(
                    "Request failed ({}): {}",
                    status, body
                )));
            }
            GitHubResult::FailedOnTheirSide { status, body } => {
                return Err(PushError::GitHubError(format!(
                    "GitHub server error ({}): {}",
                    status, body
                )));
            }
            GitHubResult::Timeout(msg) => {
                return Err(PushError::GitHubError(format!("Request timed out: {}", msg)));
            }
        };

        // Create commit record
        let _ = queries::commits::create(pool, version.id, owner.id, &spec_content, &commit_sha)
            .await
            .map_err(|e| PushError::DatabaseError(e.to_string()))?;

        // Log
        let _ = queries::log_messages::create(
            pool,
            Some(version.id),
            Some(owner.id),
            LogLevel::Info,
            &format!("Deprecated by {}", owner.email),
            None,
            None,
        )
        .await;

        updated_versions.push(version.name.clone());
    }

    Ok(updated_versions)
}

/// Delete a specific version from GitHub
pub async fn delete_version(
    pool: &PgPool,
    github: &GitHubClient,
    owner: &Owner,
    pod: &Pod,
    version: &PodVersion,
) -> Result<(), PushError> {
    // Calculate destination path
    let destination_path = version.destination_path(&pod.name, pod.created_at);

    // Get file SHA (required for deletion)
    let sha = github
        .get_file_sha(&destination_path)
        .await
        .ok_or_else(|| PushError::GitHubError("File not found on GitHub".to_string()))?;

    // Commit message
    let commit_message = format!("[Delete] {} ({})", pod.name, version.name);

    // Delete from GitHub
    let github_result = github
        .delete_file(&destination_path, &commit_message, &owner.name, &owner.email, &sha)
        .await;

    match github_result {
        GitHubResult::Success(_) => {}
        GitHubResult::FailedOnOurSide { status, body } => {
            return Err(PushError::GitHubError(format!(
                "Request failed ({}): {}",
                status, body
            )));
        }
        GitHubResult::FailedOnTheirSide { status, body } => {
            return Err(PushError::GitHubError(format!(
                "GitHub server error ({}): {}",
                status, body
            )));
        }
        GitHubResult::Timeout(msg) => {
            return Err(PushError::GitHubError(format!("Request timed out: {}", msg)));
        }
    }

    // Mark version as deleted in database
    queries::versions::mark_deleted(pool, version.id)
        .await
        .map_err(|e| PushError::DatabaseError(e.to_string()))?;

    // Log
    let _ = queries::log_messages::create(
        pool,
        Some(version.id),
        Some(owner.id),
        crate::db::models::LogLevel::Warning,
        &format!("Deleted by {}", owner.email),
        None,
        None,
    )
    .await;

    Ok(())
}
