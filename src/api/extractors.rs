use axum::{
    extract::FromRequestParts,
    http::{header, request::Parts},
};
use std::sync::Arc;

use crate::db::models::{Owner, Session};
use crate::db::queries;
use crate::error::ApiError;
use crate::AppState;

/// Authenticated owner with their session
pub struct AuthenticatedOwner {
    pub session: Session,
    pub owner: Owner,
}

/// Extractor for optional authentication (does not require login)
pub struct MaybeAuth(pub Option<AuthenticatedOwner>);

/// Extractor that requires authentication
pub struct RequireAuth(pub AuthenticatedOwner);

impl FromRequestParts<Arc<AppState>> for MaybeAuth {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        let token = extract_token_from_header(parts);

        if let Some(token) = token {
            if !token.is_empty() {
                if let Some(session) = queries::sessions::with_token(&state.db, &token).await? {
                    // Prolong session on successful auth
                    queries::sessions::prolong(&state.db, session.id).await?;

                    let owner = queries::owners::find_by_id(&state.db, session.owner_id)
                        .await?
                        .ok_or_else(|| {
                            ApiError::Internal("Owner not found for session".into())
                        })?;

                    return Ok(MaybeAuth(Some(AuthenticatedOwner { session, owner })));
                }
            }
        }

        Ok(MaybeAuth(None))
    }
}

impl FromRequestParts<Arc<AppState>> for RequireAuth {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        let MaybeAuth(auth) = MaybeAuth::from_request_parts(parts, state).await?;

        match auth {
            Some(authenticated) => Ok(RequireAuth(authenticated)),
            None => {
                let token = extract_token_from_header(parts);
                if token.is_none() || token.as_ref().map(|t| t.is_empty()).unwrap_or(true) {
                    Err(ApiError::Unauthorized(
                        "Please supply an authentication token.".into(),
                    ))
                } else {
                    Err(ApiError::Unauthorized(
                        "Authentication token is invalid or unverified. \
                         Either verify it with the email that was sent or register a new session."
                            .into(),
                    ))
                }
            }
        }
    }
}

fn extract_token_from_header(parts: &Parts) -> Option<String> {
    parts
        .headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Token ")
        .map(|s| s.trim().to_string())
}

/// Extract client IP from request
pub fn extract_client_ip(parts: &Parts) -> String {
    // Try X-Forwarded-For first (for proxied requests)
    if let Some(forwarded) = parts.headers.get("X-Forwarded-For") {
        if let Ok(value) = forwarded.to_str() {
            if let Some(ip) = value.split(',').next() {
                return ip.trim().to_string();
            }
        }
    }

    // Fall back to X-Real-IP
    if let Some(real_ip) = parts.headers.get("X-Real-IP") {
        if let Ok(value) = real_ip.to_str() {
            return value.trim().to_string();
        }
    }

    // Default to unknown
    "unknown".to_string()
}
