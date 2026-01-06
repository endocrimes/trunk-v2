//! Common test utilities and helpers

use axum_test::TestServer;
use sqlx::PgPool;
use std::sync::Arc;
use wiremock::MockServer;

use trunk_cocoapods::config::{Config, Environment, GitHubConfig, SmtpConfig};
use trunk_cocoapods::services::email::EmailService;
use trunk_cocoapods::services::github::GitHubClient;
use trunk_cocoapods::AppState;

/// Test configuration with mock services
pub struct TestConfig {
    pub mock_github: MockServer,
    pub config: Config,
}

impl TestConfig {
    pub async fn new() -> Self {
        let mock_github = MockServer::start().await;

        let config = Config {
            database_url: std::env::var("DATABASE_URL")
                .unwrap_or_else(|_| "postgres://localhost/trunk_cocoapods_test".to_string()),
            environment: Environment::Test,
            port: 0,
            host: "127.0.0.1".to_string(),
            github: GitHubConfig {
                username: "test-user".to_string(),
                email: "test@example.com".to_string(),
                token: "test-token".to_string(),
                repo: "CocoaPods/Specs".to_string(),
            },
            smtp: SmtpConfig {
                host: "localhost".to_string(),
                port: 587,
                username: "test".to_string(),
                password: "test".to_string(),
            },
            admin_password_hash: "test-hash".to_string(),
            push_allowed: true,
            push_allow_owner_id: None,
            incoming_hook_path: Some("test-secret-path".to_string()),
            outgoing_hook_path: None,
            slack_dispute_token: None,
            minimum_cocoapods_version: "1.0.0".to_string(),
            webhooks_enabled: false,
            rate_limit_enabled: false,
            hourly_rate_limit: 100,
        };

        Self {
            mock_github,
            config,
        }
    }
}

/// Create a test database pool
pub async fn create_test_pool() -> PgPool {
    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://localhost/trunk_cocoapods_test".to_string());

    PgPool::connect(&database_url)
        .await
        .expect("Failed to connect to test database")
}

/// Create test app state with mock services
pub async fn create_test_state(pool: PgPool, config: Config) -> Arc<AppState> {
    let templates = tera::Tera::new("templates/**/*.html").expect("Failed to load templates");
    let github = GitHubClient::new(&config.github);

    // Create a mock email service (will fail to send but won't panic)
    let email = EmailService::new(&config.smtp).expect("Failed to create email service");

    Arc::new(AppState {
        config,
        db: pool,
        templates,
        github,
        email,
        slack: None,
    })
}

/// Create a test server with the full application router
pub async fn create_test_server(state: Arc<AppState>) -> TestServer {
    let app = trunk_cocoapods::create_app(state);
    TestServer::new(app).expect("Failed to create test server")
}

/// Helper to generate a random test token
pub fn generate_test_token() -> String {
    use rand::Rng;
    let bytes: [u8; 16] = rand::thread_rng().gen();
    hex::encode(bytes)
}

/// Helper to create test spec JSON
pub fn create_test_spec(name: &str, version: &str) -> serde_json::Value {
    serde_json::json!({
        "name": name,
        "version": version,
        "summary": "A test pod",
        "homepage": "https://example.com",
        "license": "MIT",
        "authors": {
            "Test Author": "test@example.com"
        },
        "source": {
            "git": "https://github.com/example/test.git",
            "tag": version
        },
        "platforms": {
            "ios": "12.0"
        },
        "source_files": "Sources/**/*.swift"
    })
}

/// Clean up test data for a specific pod name
pub async fn cleanup_test_pod(pool: &PgPool, pod_name: &str) {
    // Delete in order to respect foreign keys
    sqlx::query(
        r#"
        DELETE FROM commits WHERE pod_version_id IN (
            SELECT pv.id FROM pod_versions pv
            JOIN pods p ON pv.pod_id = p.id
            WHERE p.name = $1
        )
        "#,
    )
    .bind(pod_name)
    .execute(pool)
    .await
    .ok();

    sqlx::query(
        r#"
        DELETE FROM log_messages WHERE pod_version_id IN (
            SELECT pv.id FROM pod_versions pv
            JOIN pods p ON pv.pod_id = p.id
            WHERE p.name = $1
        )
        "#,
    )
    .bind(pod_name)
    .execute(pool)
    .await
    .ok();

    sqlx::query(
        r#"
        DELETE FROM pod_versions WHERE pod_id IN (
            SELECT id FROM pods WHERE name = $1
        )
        "#,
    )
    .bind(pod_name)
    .execute(pool)
    .await
    .ok();

    sqlx::query("DELETE FROM owners_pods WHERE pod_id IN (SELECT id FROM pods WHERE name = $1)")
        .bind(pod_name)
        .execute(pool)
        .await
        .ok();

    sqlx::query("DELETE FROM pods WHERE name = $1")
        .bind(pod_name)
        .execute(pool)
        .await
        .ok();
}

/// Clean up test owner by email
pub async fn cleanup_test_owner(pool: &PgPool, email: &str) {
    sqlx::query("DELETE FROM sessions WHERE owner_id IN (SELECT id FROM owners WHERE email = $1)")
        .bind(email)
        .execute(pool)
        .await
        .ok();

    sqlx::query("DELETE FROM owners_pods WHERE owner_id IN (SELECT id FROM owners WHERE email = $1)")
        .bind(email)
        .execute(pool)
        .await
        .ok();

    sqlx::query("DELETE FROM owners WHERE email = $1")
        .bind(email)
        .execute(pool)
        .await
        .ok();
}

/// Helper to create a verified session and return the token
pub async fn create_verified_session(pool: &PgPool, email: &str, name: &str) -> String {
    let owner = sqlx::query_as::<_, (i32,)>(
        "INSERT INTO owners (email, name, created_at, updated_at)
         VALUES ($1, $2, NOW(), NOW())
         ON CONFLICT (email) DO UPDATE SET name = $2
         RETURNING id",
    )
    .bind(email)
    .bind(name)
    .fetch_one(pool)
    .await
    .unwrap();

    let token = generate_test_token();
    let verification_token = generate_test_token();

    sqlx::query(
        "INSERT INTO sessions (owner_id, token, verification_token, verified, valid_until, created_from_ip, description, created_at, updated_at)
         VALUES ($1, $2, $3, true, NOW() + INTERVAL '128 days', '127.0.0.1', 'test', NOW(), NOW())",
    )
    .bind(owner.0)
    .bind(&token)
    .bind(&verification_token)
    .execute(pool)
    .await
    .unwrap();

    token
}

/// Helper to create a verified session and return the token and owner id
pub async fn create_verified_session_with_owner_id(pool: &PgPool, email: &str, name: &str) -> (String, i32) {
    let owner = sqlx::query_as::<_, (i32,)>(
        "INSERT INTO owners (email, name, created_at, updated_at)
         VALUES ($1, $2, NOW(), NOW())
         ON CONFLICT (email) DO UPDATE SET name = $2
         RETURNING id",
    )
    .bind(email)
    .bind(name)
    .fetch_one(pool)
    .await
    .unwrap();

    let token = generate_test_token();
    let verification_token = generate_test_token();

    sqlx::query(
        "INSERT INTO sessions (owner_id, token, verification_token, verified, valid_until, created_from_ip, description, created_at, updated_at)
         VALUES ($1, $2, $3, true, NOW() + INTERVAL '128 days', '127.0.0.1', 'test', NOW(), NOW())",
    )
    .bind(owner.0)
    .bind(&token)
    .bind(&verification_token)
    .execute(pool)
    .await
    .unwrap();

    (token, owner.0)
}
