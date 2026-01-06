use axum::{
    http::{header, StatusCode},
    response::IntoResponse,
    routing::get,
    Router,
};
use std::sync::Arc;

use crate::AppState;

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/app.css", get(serve_app_css))
        .route("/app.js", get(serve_app_js))
        .route("/manage.css", get(serve_manage_css))
}

async fn serve_app_css() -> impl IntoResponse {
    match tokio::fs::read_to_string("static/app.css").await {
        Ok(content) => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "text/css")],
            content,
        ),
        Err(_) => (
            StatusCode::NOT_FOUND,
            [(header::CONTENT_TYPE, "text/plain")],
            "Not found".to_string(),
        ),
    }
}

async fn serve_app_js() -> impl IntoResponse {
    match tokio::fs::read_to_string("static/app.js").await {
        Ok(content) => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/javascript")],
            content,
        ),
        Err(_) => (
            StatusCode::NOT_FOUND,
            [(header::CONTENT_TYPE, "text/plain")],
            "Not found".to_string(),
        ),
    }
}

async fn serve_manage_css() -> impl IntoResponse {
    match tokio::fs::read_to_string("static/manage.css").await {
        Ok(content) => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "text/css")],
            content,
        ),
        Err(_) => (
            StatusCode::NOT_FOUND,
            [(header::CONTENT_TYPE, "text/plain")],
            "Not found".to_string(),
        ),
    }
}
