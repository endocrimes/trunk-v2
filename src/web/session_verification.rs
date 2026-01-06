use axum::{
    extract::{Path, State},
    response::{Html, IntoResponse},
    routing::get,
    Router,
};
use std::sync::Arc;

use crate::db::queries;
use crate::AppState;

pub fn router(state: Arc<AppState>) -> Router<Arc<AppState>> {
    Router::new()
        .route("/verify/{token}", get(verify_session))
        .with_state(state)
}

/// GET /verify/:token - Verify session via email link (HTML response)
async fn verify_session(
    State(state): State<Arc<AppState>>,
    Path(token): Path<String>,
) -> impl IntoResponse {
    match queries::sessions::with_verification_token(&state.db, &token).await {
        Ok(Some(session)) => {
            // Verify the session
            match queries::sessions::verify(&state.db, session.id).await {
                Ok(_) => Html(
                    r#"<!DOCTYPE html>
<html>
<head>
    <title>CocoaPods Trunk - Verified</title>
    <style>
        body { font-family: -apple-system, BlinkMacSystemFont, sans-serif; text-align: center; padding: 50px; }
        h1 { color: #4CAF50; }
    </style>
</head>
<body>
    <h1>Verified!</h1>
    <p>You can close this window.</p>
</body>
</html>"#
                        .to_string(),
                ),
                Err(_) => Html(
                    r#"<!DOCTYPE html>
<html>
<head>
    <title>CocoaPods Trunk - Error</title>
    <style>
        body { font-family: -apple-system, BlinkMacSystemFont, sans-serif; text-align: center; padding: 50px; }
        h1 { color: #f44336; }
    </style>
</head>
<body>
    <h1>Error</h1>
    <p>An error occurred while verifying your session.</p>
</body>
</html>"#
                        .to_string(),
                ),
            }
        }
        _ => Html(
            r#"<!DOCTYPE html>
<html>
<head>
    <title>CocoaPods Trunk - Not Found</title>
    <style>
        body { font-family: -apple-system, BlinkMacSystemFont, sans-serif; text-align: center; padding: 50px; }
        h1 { color: #f44336; }
    </style>
</head>
<body>
    <h1>Not Found</h1>
    <p>Session not found or already verified.</p>
</body>
</html>"#
                .to_string(),
        ),
    }
}
