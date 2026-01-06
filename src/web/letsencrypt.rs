use axum::{
    extract::Path,
    http::StatusCode,
    response::IntoResponse,
    routing::get,
    Router,
};
use std::sync::Arc;

use crate::AppState;

pub fn router(_state: Arc<AppState>) -> Router<Arc<AppState>> {
    Router::new().route("/acme-challenge/{token}", get(acme_challenge))
}

/// GET /acme-challenge/:token - Respond to ACME challenges for Let's Encrypt
async fn acme_challenge(Path(token): Path<String>) -> impl IntoResponse {
    // Check for ACME_TOKEN and ACME_KEY environment variables
    // Also check indexed versions (ACME_TOKEN_1, ACME_KEY_1, etc.)

    let acme_token = std::env::var("ACME_TOKEN").ok();
    let acme_key = std::env::var("ACME_KEY").ok();

    if let (Some(expected_token), Some(key)) = (acme_token, acme_key) {
        if token == expected_token {
            return (StatusCode::OK, key);
        }
    }

    // Check indexed versions
    for i in 1..=10 {
        let token_var = std::env::var(format!("ACME_TOKEN_{}", i)).ok();
        let key_var = std::env::var(format!("ACME_KEY_{}", i)).ok();

        if let (Some(expected_token), Some(key)) = (token_var, key_var) {
            if token == expected_token {
                return (StatusCode::OK, key);
            }
        }
    }

    (StatusCode::NOT_FOUND, "Not found".to_string())
}
