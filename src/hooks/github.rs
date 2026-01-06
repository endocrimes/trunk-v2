use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::post,
    Form, Router,
};
use regex::Regex;
use serde::Deserialize;
use sqlx::PgPool;
use std::sync::Arc;

use crate::db::models::{LogLevel, Owner, UNCLAIMED_OWNER_EMAIL};
use crate::db::queries;
use crate::AppState;

pub fn router(state: Arc<AppState>) -> Router<Arc<AppState>> {
    Router::new()
        .route("/github-post-receive/{path}", post(github_webhook))
        .with_state(state)
}

#[derive(Deserialize)]
struct WebhookForm {
    payload: String,
}

#[derive(Deserialize)]
struct GitHubPayload {
    #[serde(rename = "ref")]
    git_ref: Option<String>,
    commits: Option<Vec<GitHubCommit>>,
}

#[derive(Deserialize)]
struct GitHubCommit {
    id: String,
    message: String,
    added: Vec<String>,
    modified: Vec<String>,
    removed: Vec<String>,
}

/// POST /github-post-receive/:path - GitHub webhook receiver
async fn github_webhook(
    State(state): State<Arc<AppState>>,
    Path(path): Path<String>,
    Form(form): Form<WebhookForm>,
) -> impl IntoResponse {
    // Verify the secret path
    let expected_path = match &state.config.incoming_hook_path {
        Some(p) => p,
        None => return (StatusCode::NOT_FOUND, "Not found"),
    };

    if path != *expected_path {
        return (StatusCode::NOT_FOUND, "Not found");
    }

    // Parse the payload
    let payload: GitHubPayload = match serde_json::from_str(&form.payload) {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!("Failed to parse GitHub webhook payload: {}", e);
            return (StatusCode::UNPROCESSABLE_ENTITY, "Invalid payload");
        }
    };

    // Only process master branch
    if payload.git_ref.as_deref() != Some("refs/heads/master") {
        return (StatusCode::OK, "Ignored (not master branch)");
    }

    // Process commits
    let commits = match payload.commits {
        Some(c) if !c.is_empty() => c,
        _ => return (StatusCode::OK, "OK"),
    };

    // Check if there are any non-merge commits with spec files
    let has_spec_files = commits.iter().any(|commit| {
        if commit.message.starts_with("Merge") {
            return false;
        }
        commit.added.iter().chain(&commit.modified).chain(&commit.removed)
            .any(|f| f.ends_with(".podspec.json"))
    });

    if !has_spec_files {
        return (StatusCode::OK, "OK");
    }

    // Get or create the unclaimed owner for imported specs
    let unclaimed_owner = match get_or_create_unclaimed_owner(&state.db).await {
        Ok(owner) => owner,
        Err(e) => {
            tracing::error!("Failed to get unclaimed owner: {}", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, "Internal error");
        }
    };

    for commit in commits {
        // Skip merge commits
        if commit.message.starts_with("Merge") {
            continue;
        }

        // Collect all files with their status
        let added_files: Vec<&str> = commit.added.iter().map(|s| s.as_str()).collect();
        let modified_files: Vec<&str> = commit.modified.iter().map(|s| s.as_str()).collect();
        let removed_files: Vec<&str> = commit.removed.iter().map(|s| s.as_str()).collect();

        // Handle renames: if same pod/version is in both removed and added, it's a rename
        let mut renamed_pairs: Vec<(&str, &str)> = Vec::new();
        for removed in &removed_files {
            if let Some(removed_info) = parse_spec_path(removed) {
                for added in &added_files {
                    if let Some(added_info) = parse_spec_path(added) {
                        if removed_info.0 == added_info.0 && removed_info.1 == added_info.1 {
                            renamed_pairs.push((removed, added));
                        }
                    }
                }
            }
        }

        // Process added/modified files
        for file in added_files.iter().chain(&modified_files) {
            if !file.ends_with(".podspec.json") {
                continue;
            }

            let is_rename = renamed_pairs.iter().any(|(_, added)| added == file);

            if let Err(e) = process_added_file(
                &state,
                file,
                &commit.id,
                &unclaimed_owner,
                is_rename,
            )
            .await
            {
                tracing::error!("Failed to process added file {}: {}", file, e);
            }
        }

        // Process removed files (that aren't part of renames)
        for file in &removed_files {
            if !file.ends_with(".podspec.json") {
                continue;
            }

            let is_rename = renamed_pairs.iter().any(|(removed, _)| removed == file);
            if is_rename {
                continue;
            }

            if let Err(e) = process_removed_file(&state, file, &commit.id, &unclaimed_owner).await {
                tracing::error!("Failed to process removed file {}: {}", file, e);
            }
        }
    }

    (StatusCode::OK, "OK")
}

/// Parse a spec path to extract (pod_name, version)
fn parse_spec_path(path: &str) -> Option<(String, String)> {
    // Pattern: Specs/{optional shards}/PodName/Version/PodName.podspec.json
    let re = Regex::new(r"Specs/(?:[a-f0-9]/[a-f0-9]/[a-f0-9]/)?([^/]+)/([^/]+)/[^/]+\.podspec\.json$")
        .ok()?;

    re.captures(path).map(|caps| {
        (
            caps.get(1).unwrap().as_str().to_string(),
            caps.get(2).unwrap().as_str().to_string(),
        )
    })
}

async fn get_or_create_unclaimed_owner(pool: &PgPool) -> anyhow::Result<Owner> {
    match queries::owners::find_by_email(pool, UNCLAIMED_OWNER_EMAIL).await? {
        Some(owner) => Ok(owner),
        None => {
            let owner = queries::owners::create(pool, UNCLAIMED_OWNER_EMAIL, "Unclaimed").await?;
            Ok(owner)
        }
    }
}

async fn process_added_file(
    state: &Arc<AppState>,
    file_path: &str,
    commit_sha: &str,
    unclaimed_owner: &Owner,
    is_rename: bool,
) -> anyhow::Result<()> {
    let (pod_name, version_name) = match parse_spec_path(file_path) {
        Some(info) => info,
        None => {
            tracing::debug!("Skipping non-spec file: {}", file_path);
            return Ok(());
        }
    };

    tracing::info!(
        "Importing {}@{} from commit {} (rename: {})",
        pod_name,
        version_name,
        &commit_sha[..8.min(commit_sha.len())],
        is_rename
    );

    // Fetch the spec content from GitHub
    let raw_url = format!(
        "https://raw.githubusercontent.com/{}/{}/{}",
        state.config.github.repo, commit_sha, file_path
    );

    let spec_content = reqwest::get(&raw_url).await?.text().await?;

    // Validate it's valid JSON
    let spec_json: serde_json::Value = serde_json::from_str(&spec_content)?;

    // Verify the name and version match the path
    let json_name = spec_json["name"].as_str().unwrap_or("");
    let json_version = spec_json["version"].as_str().unwrap_or("");

    if json_name != pod_name || json_version != version_name {
        tracing::warn!(
            "Spec path mismatch: path says {}@{} but spec says {}@{}",
            pod_name,
            version_name,
            json_name,
            json_version
        );
        return Ok(());
    }

    // Find or create pod
    let pod = match queries::pods::find_by_name(&state.db, &pod_name, true).await? {
        Some(pod) => pod,
        None => {
            let pod = queries::pods::create(&state.db, &pod_name).await?;
            queries::pods::add_owner(&state.db, pod.id, unclaimed_owner.id).await?;
            pod
        }
    };

    // Find or create version
    let version = match queries::versions::find_by_pod_and_name(&state.db, pod.id, &version_name).await? {
        Some(v) => v,
        None => queries::versions::create(&state.db, pod.id, &version_name).await?,
    };

    // Create imported commit
    queries::commits::create_imported(
        &state.db,
        version.id,
        unclaimed_owner.id,
        &spec_content,
        commit_sha,
        is_rename,
        false,
    )
    .await?;

    // Log
    queries::log_messages::create(
        &state.db,
        Some(version.id),
        Some(unclaimed_owner.id),
        LogLevel::Info,
        &format!("Imported from GitHub commit {}", &commit_sha[..8.min(commit_sha.len())]),
        None,
        None,
    )
    .await?;

    Ok(())
}

async fn process_removed_file(
    state: &Arc<AppState>,
    file_path: &str,
    commit_sha: &str,
    unclaimed_owner: &Owner,
) -> anyhow::Result<()> {
    let (pod_name, version_name) = match parse_spec_path(file_path) {
        Some(info) => info,
        None => {
            tracing::debug!("Skipping non-spec file: {}", file_path);
            return Ok(());
        }
    };

    tracing::info!(
        "Processing deletion of {}@{} from commit {}",
        pod_name,
        version_name,
        &commit_sha[..8.min(commit_sha.len())]
    );

    // Find the pod and version
    let pod = match queries::pods::find_by_name(&state.db, &pod_name, true).await? {
        Some(pod) => pod,
        None => {
            tracing::warn!("Pod not found for deletion: {}", pod_name);
            return Ok(());
        }
    };

    let version = match queries::versions::find_by_pod_and_name(&state.db, pod.id, &version_name).await? {
        Some(v) => v,
        None => {
            tracing::warn!("Version not found for deletion: {}@{}", pod_name, version_name);
            return Ok(());
        }
    };

    // Mark version as deleted
    queries::versions::mark_deleted(&state.db, version.id).await?;

    // Create a deletion commit record
    queries::commits::create_imported(
        &state.db,
        version.id,
        unclaimed_owner.id,
        "{}",
        commit_sha,
        false,
        true,
    )
    .await?;

    // Log
    queries::log_messages::create(
        &state.db,
        Some(version.id),
        Some(unclaimed_owner.id),
        LogLevel::Warning,
        &format!("Deleted via GitHub commit {}", &commit_sha[..8.min(commit_sha.len())]),
        None,
        None,
    )
    .await?;

    Ok(())
}
