use axum::{
    extract::{Path, State},
    http::request::Parts,
    response::IntoResponse,
    routing::{delete, get, post},
    Json, Router,
};
use serde::Deserialize;
use std::sync::Arc;

use crate::api::extractors::{extract_client_ip, MaybeAuth, RequireAuth};
use crate::db::models::SessionPublicAttributes;
use crate::db::queries;
use crate::error::ApiError;
use crate::AppState;

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/", post(create_session))
        .route("/verify/{token}", get(verify_session))
        .route("/", get(get_sessions))
        .route("/", delete(delete_inactive_sessions))
        .route("/all", delete(delete_all_sessions))
}

#[derive(Deserialize)]
struct CreateSessionRequest {
    email: String,
    name: String,
    description: Option<String>,
}

#[derive(serde::Serialize)]
struct OwnerWithSessions {
    email: String,
    name: String,
    created_at: Option<chrono::NaiveDateTime>,
    sessions: Vec<SessionPublicAttributes>,
}

/// POST / - Create a new session
async fn create_session(
    State(state): State<Arc<AppState>>,
    MaybeAuth(maybe_auth): MaybeAuth,
    parts: Parts,
    Json(body): Json<CreateSessionRequest>,
) -> Result<impl IntoResponse, ApiError> {
    // Validate email format
    if !body.email.contains('@') {
        return Err(ApiError::UnprocessableEntity(
            "Invalid email address format.".into(),
        ));
    }

    // Validate name is not empty
    if body.name.trim().is_empty() {
        return Err(ApiError::UnprocessableEntity(
            "Name cannot be empty.".into(),
        ));
    }

    let client_ip = extract_client_ip(&parts);

    // Find or create owner
    let (owner, was_created) =
        queries::owners::find_or_create(&state.db, &body.email, &body.name).await?;

    // Update name if owner exists and user is authenticated as that owner
    if !was_created {
        if let Some(ref auth) = maybe_auth {
            if auth.owner.id == owner.id {
                queries::owners::update_name(&state.db, owner.id, &body.name).await?;
            }
        }
    }

    // Create session
    let session =
        queries::sessions::create(&state.db, owner.id, &client_ip, body.description.as_deref())
            .await?;

    // Send verification email
    let verification_url = format!(
        "https://trunk.cocoapods.org/sessions/verify/{}",
        session.verification_token.as_ref().unwrap()
    );

    if let Err(e) = state
        .email
        .send_session_verification(&owner.email, &owner.name, &verification_url, was_created)
        .await
    {
        tracing::error!("Failed to send verification email: {}", e);
        // Continue anyway - session is created
    }

    Ok((
        axum::http::StatusCode::CREATED,
        Json(session.to_create_response()),
    ))
}

/// GET /verify/:token - Verify a session
async fn verify_session(
    State(state): State<Arc<AppState>>,
    Path(token): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    let session = queries::sessions::with_verification_token(&state.db, &token)
        .await?
        .ok_or_else(|| ApiError::NotFound("Session not found or already verified.".into()))?;

    let verified_session = queries::sessions::verify(&state.db, session.id).await?;

    Ok(Json(verified_session.to_create_response()))
}

/// GET / - Get current owner's sessions
async fn get_sessions(
    State(state): State<Arc<AppState>>,
    RequireAuth(auth): RequireAuth,
) -> Result<impl IntoResponse, ApiError> {
    let sessions = queries::sessions::for_owner(&state.db, auth.owner.id).await?;

    let session_attrs: Vec<SessionPublicAttributes> = sessions
        .iter()
        .map(|s| s.to_public_attributes(s.id == auth.session.id))
        .collect();

    Ok(Json(OwnerWithSessions {
        email: auth.owner.email,
        name: auth.owner.name,
        created_at: auth.owner.created_at,
        sessions: session_attrs,
    }))
}

/// DELETE / - Delete inactive sessions
async fn delete_inactive_sessions(
    State(state): State<Arc<AppState>>,
    RequireAuth(auth): RequireAuth,
) -> Result<impl IntoResponse, ApiError> {
    queries::sessions::delete_inactive(&state.db, auth.owner.id, auth.session.id).await?;

    // Return current session
    Ok(Json(auth.session.to_public_attributes(true)))
}

/// DELETE /all - Delete all sessions except current
async fn delete_all_sessions(
    State(state): State<Arc<AppState>>,
    RequireAuth(auth): RequireAuth,
) -> Result<impl IntoResponse, ApiError> {
    queries::sessions::delete_all_except(&state.db, auth.owner.id, auth.session.id).await?;

    // Return current session
    Ok(Json(auth.session.to_public_attributes(true)))
}
