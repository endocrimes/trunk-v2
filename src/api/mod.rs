pub mod extractors;
pub mod owners;
pub mod pods;
pub mod sessions;

use std::sync::Arc;

use axum::Router;

use crate::AppState;

/// Build the API router
pub fn router(state: Arc<AppState>) -> Router<Arc<AppState>> {
    Router::new()
        .nest("/pods", pods::router())
        .nest("/sessions", sessions::router())
        .nest("/owners", owners::router())
        .with_state(state)
}
