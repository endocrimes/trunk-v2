use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Redirect},
    routing::{delete, get, patch, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::api::extractors::{MaybeAuth, RequireAuth};
use crate::db::models::{OwnerPublicAttributes, PodVersionPublicAttributes};
use crate::db::queries;
use crate::error::ApiError;
use crate::services::push_job;
use crate::AppState;

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/{name}", get(get_pod))
        .route("/{name}/versions/{version}", get(get_version))
        .route("/{name}/specs/latest", get(get_latest_spec))
        .route("/{name}/specs/{version}", get(get_version_spec))
        .route("/", post(push_pod))
        .route("/{name}/deprecated", patch(deprecate_pod))
        .route("/{name}/{version}", delete(delete_version))
        .route("/{name}/owners", patch(add_owner))
        .route("/{name}/owners/{email}", delete(remove_owner))
}

#[derive(Serialize)]
struct PodResponse {
    versions: Vec<PodVersionPublicAttributes>,
    owners: Vec<OwnerPublicAttributes>,
}

/// GET /:name - Get pod info and versions
async fn get_pod(
    State(state): State<Arc<AppState>>,
    MaybeAuth(_): MaybeAuth,
    Path(name): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    let pod = queries::pods::find_by_name(&state.db, &name, false)
        .await?
        .ok_or_else(|| ApiError::NotFound("No pod found with the specified name.".into()))?;

    let versions = queries::versions::published_for_pod(&state.db, pod.id).await?;

    if versions.is_empty() {
        return Err(ApiError::NotFound(
            "No pod found with the specified name.".into(),
        ));
    }

    let owners = queries::pods::get_owners(&state.db, pod.id).await?;

    Ok(Json(PodResponse {
        versions: versions.iter().map(Into::into).collect(),
        owners: owners.iter().map(Into::into).collect(),
    }))
}

#[derive(Serialize)]
struct VersionResponse {
    messages: Vec<crate::db::models::LogMessagePublicAttributes>,
    data_url: String,
}

/// GET /:name/versions/:version - Get version details
async fn get_version(
    State(state): State<Arc<AppState>>,
    MaybeAuth(_): MaybeAuth,
    Path((name, version)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    let pod = queries::pods::find_by_name(&state.db, &name, false)
        .await?
        .ok_or_else(|| ApiError::NotFound("No pod found with the specified name.".into()))?;

    let pod_version = queries::versions::find_published(&state.db, pod.id, &version)
        .await?
        .ok_or_else(|| ApiError::NotFound("No version found with the specified name.".into()))?;

    let messages = queries::log_messages::for_version(&state.db, pod_version.id).await?;
    let commit = queries::commits::latest_for_version(&state.db, pod_version.id)
        .await?
        .ok_or_else(|| ApiError::Internal("Version has no commits".into()))?;

    let data_url = pod_version.data_url(&pod.name, pod.created_at, &state.config.github.repo, &commit.sha);

    Ok(Json(VersionResponse {
        messages: messages.iter().map(Into::into).collect(),
        data_url,
    }))
}

/// GET /:name/specs/latest - Redirect to latest podspec
async fn get_latest_spec(
    State(state): State<Arc<AppState>>,
    MaybeAuth(_): MaybeAuth,
    Path(name): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    let pod = queries::pods::find_by_name(&state.db, &name, false)
        .await?
        .ok_or_else(|| ApiError::NotFound("No pod found with the specified name.".into()))?;

    let version = queries::versions::latest_published(&state.db, pod.id)
        .await?
        .ok_or_else(|| ApiError::NotFound("No published versions found.".into()))?;

    let commit = queries::commits::latest_for_version(&state.db, version.id)
        .await?
        .ok_or_else(|| ApiError::Internal("Version has no commits".into()))?;

    let url = version.data_url(&pod.name, pod.created_at, &state.config.github.repo, &commit.sha);

    Ok(Redirect::to(&url))
}

/// GET /:name/specs/:version - Redirect to specific podspec
async fn get_version_spec(
    State(state): State<Arc<AppState>>,
    MaybeAuth(_): MaybeAuth,
    Path((name, version)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    let pod = queries::pods::find_by_name(&state.db, &name, false)
        .await?
        .ok_or_else(|| ApiError::NotFound("No pod found with the specified name.".into()))?;

    let pod_version = queries::versions::find_published(&state.db, pod.id, &version)
        .await?
        .ok_or_else(|| ApiError::NotFound("No version found with the specified name.".into()))?;

    let commit = queries::commits::latest_for_version(&state.db, pod_version.id)
        .await?
        .ok_or_else(|| ApiError::Internal("Version has no commits".into()))?;

    let url = pod_version.data_url(&pod.name, pod.created_at, &state.config.github.repo, &commit.sha);

    Ok(Redirect::to(&url))
}

#[derive(Deserialize)]
struct PushQuery {
    #[allow(dead_code)]
    allow_warnings: Option<bool>,
}

/// POST / - Push a new pod version
async fn push_pod(
    State(state): State<Arc<AppState>>,
    RequireAuth(auth): RequireAuth,
    Query(_query): Query<PushQuery>,
    _headers: axum::http::HeaderMap,
    body: String,
) -> Result<impl IntoResponse, ApiError> {
    // Check if pushes are allowed
    if !state.config.push_allowed
        && state.config.push_allow_owner_id != Some(auth.owner.id)
    {
        return Err(ApiError::ServiceUnavailable(
            "We have closed pushing to CocoaPods trunk, please see https://twitter.com/CocoaPods for details".into(),
        ));
    }

    // Parse the spec JSON
    let spec: serde_json::Value = serde_json::from_str(&body)
        .map_err(|_| ApiError::BadRequest("Invalid JSON data provided.".into()))?;

    let spec_name = spec["name"]
        .as_str()
        .ok_or_else(|| ApiError::UnprocessableEntity("Spec is missing 'name' field.".into()))?;

    let spec_version = spec["version"]
        .as_str()
        .ok_or_else(|| ApiError::UnprocessableEntity("Spec is missing 'version' field.".into()))?;

    // Execute the push job
    let result = push_job::execute(
        &state.db,
        &state.github,
        &auth.owner,
        spec_name,
        spec_version,
        &spec,
    )
    .await
    .map_err(ApiError::from)?;

    // Send email notifications to all pod owners
    let owners = queries::pods::get_owners(&state.db, result.pod.id).await?;
    for owner in &owners {
        let _ = state
            .email
            .send_new_version_notification(
                &owner.email,
                spec_name,
                spec_version,
                &auth.owner.email,
                &result.commit_url,
            )
            .await;
    }

    Ok((
        StatusCode::CREATED,
        [("Location", format!("/{}/versions/{}", spec_name, spec_version))],
        Json(serde_json::json!({
            "data_url": result.version.data_url(
                &result.pod.name,
                result.pod.created_at,
                &state.config.github.repo,
                &result.commit.sha
            )
        })),
    ))
}

#[derive(Deserialize)]
struct DeprecateRequest {
    in_favor_of: Option<String>,
}

/// PATCH /:name/deprecated - Deprecate a pod
async fn deprecate_pod(
    State(state): State<Arc<AppState>>,
    RequireAuth(auth): RequireAuth,
    Path(name): Path<String>,
    Json(body): Json<DeprecateRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let pod = queries::pods::find_by_name_and_owner(&state.db, &name, auth.owner.id, false)
        .await?
        .ok_or_else(|| ApiError::Forbidden("You are not allowed to deprecate this pod.".into()))?;

    // Validate in_favor_of if provided
    if let Some(ref favor) = body.in_favor_of {
        if queries::pods::find_by_name(&state.db, favor, false)
            .await?
            .is_none()
        {
            return Err(ApiError::UnprocessableEntity(format!(
                "The pod '{}' does not exist.",
                favor
            )));
        }
    }

    // Deprecate all versions on GitHub
    let updated_versions = push_job::deprecate(
        &state.db,
        &state.github,
        &auth.owner,
        &pod,
        body.in_favor_of.as_deref(),
    )
    .await
    .map_err(ApiError::from)?;

    // Send email notifications to all pod owners
    let owners = queries::pods::get_owners(&state.db, pod.id).await?;
    for owner in &owners {
        let _ = state
            .email
            .send_deprecation_notification(
                &owner.email,
                &pod.name,
                &auth.owner.email,
                body.in_favor_of.as_deref(),
            )
            .await;
    }

    Ok(Json(serde_json::json!({
        "versions_deprecated": updated_versions
    })))
}

/// DELETE /:name/:version - Delete a version
async fn delete_version(
    State(state): State<Arc<AppState>>,
    RequireAuth(auth): RequireAuth,
    Path((name, version)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    let pod = queries::pods::find_by_name_and_owner(&state.db, &name, auth.owner.id, false)
        .await?
        .ok_or_else(|| ApiError::Forbidden("You are not allowed to delete versions of this pod.".into()))?;

    let pod_version = queries::versions::find_by_pod_and_name(&state.db, pod.id, &version)
        .await?
        .ok_or_else(|| ApiError::NotFound("No version found with the specified name.".into()))?;

    if pod_version.deleted {
        return Err(ApiError::UnprocessableEntity(
            "This version has already been deleted.".into(),
        ));
    }

    // Delete from GitHub and mark as deleted
    push_job::delete_version(&state.db, &state.github, &auth.owner, &pod, &pod_version)
        .await
        .map_err(ApiError::from)?;

    // Send email notifications to all pod owners
    let owners = queries::pods::get_owners(&state.db, pod.id).await?;
    for owner in &owners {
        let _ = state
            .email
            .send_deletion_notification(&owner.email, &pod.name, &version, &auth.owner.email)
            .await;
    }

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct AddOwnerRequest {
    email: String,
}

/// PATCH /:name/owners - Add an owner
async fn add_owner(
    State(state): State<Arc<AppState>>,
    RequireAuth(auth): RequireAuth,
    Path(name): Path<String>,
    Json(body): Json<AddOwnerRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let pod = queries::pods::find_by_name_and_owner(&state.db, &name, auth.owner.id, false)
        .await?
        .ok_or_else(|| ApiError::Forbidden("You are not allowed to manage owners for this pod.".into()))?;

    let new_owner = queries::owners::find_by_email(&state.db, &body.email)
        .await?
        .ok_or_else(|| {
            ApiError::NotFound(format!(
                "No owner found with the email '{}'. They must register first.",
                body.email
            ))
        })?;

    queries::pods::add_owner(&state.db, pod.id, new_owner.id).await?;

    let owners = queries::pods::get_owners(&state.db, pod.id).await?;

    Ok(Json(
        owners
            .iter()
            .map(OwnerPublicAttributes::from)
            .collect::<Vec<_>>(),
    ))
}

/// DELETE /:name/owners/:email - Remove an owner
async fn remove_owner(
    State(state): State<Arc<AppState>>,
    RequireAuth(auth): RequireAuth,
    Path((name, email)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    let pod = queries::pods::find_by_name_and_owner(&state.db, &name, auth.owner.id, false)
        .await?
        .ok_or_else(|| ApiError::Forbidden("You are not allowed to manage owners for this pod.".into()))?;

    let owner_to_remove = queries::owners::find_by_email(&state.db, &email)
        .await?
        .ok_or_else(|| ApiError::NotFound("Owner not found.".into()))?;

    if !queries::pods::is_owner(&state.db, pod.id, owner_to_remove.id).await? {
        return Err(ApiError::NotFound(
            "This owner does not own this pod.".into(),
        ));
    }

    queries::pods::remove_owner(&state.db, pod.id, owner_to_remove.id).await?;

    // If no owners left, assign to unclaimed
    let owners = queries::pods::get_owners(&state.db, pod.id).await?;
    if owners.is_empty() {
        if let Some(unclaimed) = queries::owners::unclaimed(&state.db).await? {
            queries::pods::add_owner(&state.db, pod.id, unclaimed.id).await?;
        }
    }

    let owners = queries::pods::get_owners(&state.db, pod.id).await?;

    Ok(Json(
        owners
            .iter()
            .map(OwnerPublicAttributes::from)
            .collect::<Vec<_>>(),
    ))
}
