pub mod api;
pub mod config;
pub mod db;
pub mod error;
pub mod hooks;
pub mod middleware;
pub mod services;
pub mod utils;
pub mod web;

use std::sync::Arc;

use axum::Router;
use sqlx::PgPool;
use tera::Tera;
use tower_http::trace::TraceLayer;

use crate::config::Config;

/// Shared application state
pub struct AppState {
    pub config: Config,
    pub db: PgPool,
    pub templates: Tera,
    pub github: services::github::GitHubClient,
    pub email: services::email::EmailService,
    pub slack: Option<services::slack::SlackService>,
}

impl AppState {
    pub async fn new(config: Config) -> anyhow::Result<Self> {
        let db = db::create_pool(&config.database_url).await?;

        let templates = Tera::new("templates/**/*.html")?;

        let github = services::github::GitHubClient::new(&config.github);
        let email = services::email::EmailService::new(&config.smtp)?;
        let slack = config
            .slack_dispute_token
            .as_ref()
            .map(|token| services::slack::SlackService::new(token));

        Ok(Self {
            config,
            db,
            templates,
            github,
            email,
            slack,
        })
    }
}

/// Build the main application router
pub fn create_app(state: Arc<AppState>) -> Router {
    // Build the API router with optional rate limiting
    let api_router = if state.config.rate_limit_enabled {
        api::router(state.clone())
            .layer(middleware::rate_limit::create_rate_limit_layer(
                state.config.hourly_rate_limit,
            ))
    } else {
        api::router(state.clone())
    };

    Router::new()
        .nest("/api/v1", api_router)
        .nest("/hooks", hooks::router(state.clone()))
        .nest("/manage", web::manage::router(state.clone()))
        .nest("/disputes", web::disputes::router(state.clone()))
        .nest(
            "/sessions",
            web::session_verification::router(state.clone()),
        )
        .nest("/.well-known", web::letsencrypt::router(state.clone()))
        .nest("/assets", web::assets::router())
        .route(
            "/",
            axum::routing::get(|| async { axum::response::Redirect::to("/disputes") }),
        )
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
