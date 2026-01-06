//! Integration tests for the Sessions API

mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::json;

/// Test creating a new session
#[tokio::test]
async fn test_create_session_new_user() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;

    // Clean up any existing test data
    let test_email = "test_create_session@example.com";
    cleanup_test_owner(&pool, test_email).await;

    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    let response = server
        .post("/api/v1/sessions")
        .json(&json!({
            "email": test_email,
            "name": "Test User",
            "description": "Test session"
        }))
        .await;

    assert_eq!(response.status_code(), StatusCode::CREATED);

    let body: serde_json::Value = response.json();
    assert!(body.get("token").is_some());
    assert!(body.get("valid_until").is_some());
    assert_eq!(body["verified"], false);

    // Clean up
    cleanup_test_owner(&pool, test_email).await;
}

/// Test creating session for existing user
#[tokio::test]
async fn test_create_session_existing_user() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;

    let test_email = "test_existing_session@example.com";
    cleanup_test_owner(&pool, test_email).await;

    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    // Create first session
    let response1 = server
        .post("/api/v1/sessions")
        .json(&json!({
            "email": test_email,
            "name": "Test User",
            "description": "First session"
        }))
        .await;

    assert_eq!(response1.status_code(), StatusCode::CREATED);

    // Create second session for same user
    let response2 = server
        .post("/api/v1/sessions")
        .json(&json!({
            "email": test_email,
            "name": "Test User",
            "description": "Second session"
        }))
        .await;

    assert_eq!(response2.status_code(), StatusCode::CREATED);

    let body1: serde_json::Value = response1.json();
    let body2: serde_json::Value = response2.json();

    // Should have different tokens
    assert_ne!(body1["token"], body2["token"]);

    // Clean up
    cleanup_test_owner(&pool, test_email).await;
}

/// Test session creation with invalid email
#[tokio::test]
async fn test_create_session_invalid_email() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;
    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    let response = server
        .post("/api/v1/sessions")
        .json(&json!({
            "email": "not-an-email",
            "name": "Test User",
            "description": "Test session"
        }))
        .await;

    assert_eq!(response.status_code(), StatusCode::UNPROCESSABLE_ENTITY);
}

/// Test session creation with empty name
#[tokio::test]
async fn test_create_session_empty_name() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;
    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    let response = server
        .post("/api/v1/sessions")
        .json(&json!({
            "email": "test@example.com",
            "name": "",
            "description": "Test session"
        }))
        .await;

    assert_eq!(response.status_code(), StatusCode::UNPROCESSABLE_ENTITY);
}

/// Test getting sessions with valid auth
#[tokio::test]
async fn test_get_sessions_authenticated() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;

    let test_email = "test_get_sessions@example.com";
    cleanup_test_owner(&pool, test_email).await;

    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    // Create and verify a session
    let create_response = server
        .post("/api/v1/sessions")
        .json(&json!({
            "email": test_email,
            "name": "Test User",
            "description": "Test session"
        }))
        .await;

    let create_body: serde_json::Value = create_response.json();
    let token = create_body["token"].as_str().unwrap();

    // Manually verify the session in database for testing
    sqlx::query("UPDATE sessions SET verified = true WHERE token = $1")
        .bind(token)
        .execute(&pool)
        .await
        .unwrap();

    // Get sessions with auth
    let response = server
        .get("/api/v1/sessions")
        .authorization(format!("Token {}", token))
        .await;

    assert_eq!(response.status_code(), StatusCode::OK);

    let body: serde_json::Value = response.json();
    assert!(body["sessions"].as_array().is_some());

    // Clean up
    cleanup_test_owner(&pool, test_email).await;
}

/// Test getting sessions without auth
#[tokio::test]
async fn test_get_sessions_unauthenticated() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;
    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    let response = server.get("/api/v1/sessions").await;

    assert_eq!(response.status_code(), StatusCode::UNAUTHORIZED);
}

/// Test getting sessions with invalid token
#[tokio::test]
async fn test_get_sessions_invalid_token() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;
    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    let response = server
        .get("/api/v1/sessions")
        .authorization("Token invalid-token-here")
        .await;

    assert_eq!(response.status_code(), StatusCode::UNAUTHORIZED);
}

/// Test getting sessions with unverified token
#[tokio::test]
async fn test_get_sessions_unverified_token() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;

    let test_email = "test_unverified_session@example.com";
    cleanup_test_owner(&pool, test_email).await;

    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    // Create session (unverified by default)
    let create_response = server
        .post("/api/v1/sessions")
        .json(&json!({
            "email": test_email,
            "name": "Test User",
            "description": "Test session"
        }))
        .await;

    let create_body: serde_json::Value = create_response.json();
    let token = create_body["token"].as_str().unwrap();

    // Try to access with unverified token
    let response = server
        .get("/api/v1/sessions")
        .authorization(format!("Token {}", token))
        .await;

    assert_eq!(response.status_code(), StatusCode::UNAUTHORIZED);

    // Clean up
    cleanup_test_owner(&pool, test_email).await;
}

/// Test session verification via verification token
#[tokio::test]
async fn test_verify_session() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;

    let test_email = "test_verify_session@example.com";
    cleanup_test_owner(&pool, test_email).await;

    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    // Create session
    let create_response = server
        .post("/api/v1/sessions")
        .json(&json!({
            "email": test_email,
            "name": "Test User",
            "description": "Test session"
        }))
        .await;

    let create_body: serde_json::Value = create_response.json();
    let token = create_body["token"].as_str().unwrap();

    // Get verification token from database
    let verification_token: String = sqlx::query_scalar(
        "SELECT verification_token FROM sessions WHERE token = $1"
    )
    .bind(token)
    .fetch_one(&pool)
    .await
    .unwrap();

    // Verify session
    let response = server
        .get(&format!("/api/v1/sessions/verify/{}", verification_token))
        .await;

    assert_eq!(response.status_code(), StatusCode::OK);

    // Check session is now verified
    let verified: bool = sqlx::query_scalar(
        "SELECT verified FROM sessions WHERE token = $1"
    )
    .bind(token)
    .fetch_one(&pool)
    .await
    .unwrap();

    assert!(verified);

    // Clean up
    cleanup_test_owner(&pool, test_email).await;
}

/// Test verification with invalid token
#[tokio::test]
async fn test_verify_session_invalid_token() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;
    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    let response = server
        .get("/api/v1/sessions/verify/invalid-verification-token")
        .await;

    assert_eq!(response.status_code(), StatusCode::NOT_FOUND);
}

/// Test deleting inactive sessions
#[tokio::test]
async fn test_delete_inactive_sessions() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;

    let test_email = "test_delete_inactive@example.com";
    cleanup_test_owner(&pool, test_email).await;

    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    // Create first session
    let create_response1 = server
        .post("/api/v1/sessions")
        .json(&json!({
            "email": test_email,
            "name": "Test User",
            "description": "Session 1"
        }))
        .await;

    let body1: serde_json::Value = create_response1.json();
    let token1 = body1["token"].as_str().unwrap().to_string();

    // Verify the first session
    sqlx::query("UPDATE sessions SET verified = true WHERE token = $1")
        .bind(&token1)
        .execute(&pool)
        .await
        .unwrap();

    // Create second session (remains unverified)
    let _create_response2 = server
        .post("/api/v1/sessions")
        .json(&json!({
            "email": test_email,
            "name": "Test User",
            "description": "Session 2"
        }))
        .await;

    // Delete inactive sessions using first session's token
    let response = server
        .delete("/api/v1/sessions")
        .authorization(format!("Token {}", token1))
        .await;

    assert_eq!(response.status_code(), StatusCode::OK);

    // Clean up
    cleanup_test_owner(&pool, test_email).await;
}

/// Test deleting all sessions except current
#[tokio::test]
async fn test_delete_all_sessions_except_current() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;

    let test_email = "test_delete_all@example.com";
    cleanup_test_owner(&pool, test_email).await;

    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    // Create first session and verify
    let create_response1 = server
        .post("/api/v1/sessions")
        .json(&json!({
            "email": test_email,
            "name": "Test User",
            "description": "Session 1"
        }))
        .await;

    let body1: serde_json::Value = create_response1.json();
    let token1 = body1["token"].as_str().unwrap().to_string();

    sqlx::query("UPDATE sessions SET verified = true WHERE token = $1")
        .bind(&token1)
        .execute(&pool)
        .await
        .unwrap();

    // Create second session and verify
    let create_response2 = server
        .post("/api/v1/sessions")
        .json(&json!({
            "email": test_email,
            "name": "Test User",
            "description": "Session 2"
        }))
        .await;

    let body2: serde_json::Value = create_response2.json();
    let token2 = body2["token"].as_str().unwrap().to_string();

    sqlx::query("UPDATE sessions SET verified = true WHERE token = $1")
        .bind(&token2)
        .execute(&pool)
        .await
        .unwrap();

    // Count sessions before
    let count_before: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sessions s JOIN owners o ON s.owner_id = o.id WHERE o.email = $1"
    )
    .bind(test_email)
    .fetch_one(&pool)
    .await
    .unwrap();

    assert!(count_before >= 2);

    // Delete all except current
    let response = server
        .delete("/api/v1/sessions/all")
        .authorization(format!("Token {}", token1))
        .await;

    assert_eq!(response.status_code(), StatusCode::OK);

    // Count sessions after - should be 1 (current session)
    let count_after: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sessions s JOIN owners o ON s.owner_id = o.id WHERE o.email = $1"
    )
    .bind(test_email)
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!(count_after, 1);

    // Clean up
    cleanup_test_owner(&pool, test_email).await;
}
