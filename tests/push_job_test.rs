//! Tests for push_job service functionality
//! These tests verify the push workflow logic

mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::json;
use wiremock::matchers::{method, path_regex};
use wiremock::{Mock, ResponseTemplate};

/// Test that pushing a duplicate version is rejected
#[tokio::test]
async fn test_push_duplicate_version_rejected() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;

    let test_email = "test_duplicate@example.com";
    let pod_name = "DuplicateTestPod";

    cleanup_test_pod(&pool, pod_name).await;
    cleanup_test_owner(&pool, test_email).await;

    let (token, owner_id) = create_verified_session_with_owner_id(&pool, test_email, "Test User").await;

    // Create pod and version with commit (published)
    let pod = sqlx::query_as::<_, (i32,)>(
        "INSERT INTO pods (name, normalized_name, deleted, created_at, updated_at)
         VALUES ($1, LOWER($1), false, NOW(), NOW())
         RETURNING id",
    )
    .bind(pod_name)
    .fetch_one(&pool)
    .await
    .unwrap();

    sqlx::query("INSERT INTO owners_pods (owner_id, pod_id) VALUES ($1, $2)")
        .bind(owner_id)
        .bind(pod.0)
        .execute(&pool)
        .await
        .unwrap();

    let version = sqlx::query_as::<_, (i32,)>(
        "INSERT INTO pod_versions (pod_id, name, deleted, created_at, updated_at)
         VALUES ($1, '1.0.0', false, NOW(), NOW())
         RETURNING id",
    )
    .bind(pod.0)
    .fetch_one(&pool)
    .await
    .unwrap();

    // Add commit to make it published
    sqlx::query(
        "INSERT INTO commits (pod_version_id, committer_id, specification_data, sha, imported, renamed_file_during_import, deleted_file_during_import, created_at, updated_at)
         VALUES ($1, $2, '{}', 'abc123', false, false, false, NOW(), NOW())",
    )
    .bind(version.0)
    .bind(owner_id)
    .execute(&pool)
    .await
    .unwrap();

    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    // Try to push same version again
    let spec = create_test_spec(pod_name, "1.0.0");

    let response = server
        .post("/api/v1/pods")
        .authorization(format!("Token {}", token))
        .json(&spec)
        .await;

    assert_eq!(response.status_code(), StatusCode::CONFLICT);

    // Clean up
    cleanup_test_pod(&pool, pod_name).await;
    cleanup_test_owner(&pool, test_email).await;
}

/// Test that spec JSON validation works
#[tokio::test]
async fn test_push_invalid_spec_json() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;

    let test_email = "test_invalid_spec@example.com";
    cleanup_test_owner(&pool, test_email).await;

    let (token, _) = create_verified_session_with_owner_id(&pool, test_email, "Test User").await;

    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    // Push invalid JSON
    let response = server
        .post("/api/v1/pods")
        .authorization(format!("Token {}", token))
        .text("not valid json")
        .await;

    assert_eq!(response.status_code(), StatusCode::BAD_REQUEST);

    // Clean up
    cleanup_test_owner(&pool, test_email).await;
}

/// Test that spec without name is rejected
#[tokio::test]
async fn test_push_spec_missing_name() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;

    let test_email = "test_missing_name@example.com";
    cleanup_test_owner(&pool, test_email).await;

    let (token, _) = create_verified_session_with_owner_id(&pool, test_email, "Test User").await;

    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    // Push spec without name
    let spec = json!({
        "version": "1.0.0",
        "summary": "Missing name"
    });

    let response = server
        .post("/api/v1/pods")
        .authorization(format!("Token {}", token))
        .json(&spec)
        .await;

    assert_eq!(response.status_code(), StatusCode::UNPROCESSABLE_ENTITY);

    // Clean up
    cleanup_test_owner(&pool, test_email).await;
}

/// Test that spec without version is rejected
#[tokio::test]
async fn test_push_spec_missing_version() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;

    let test_email = "test_missing_version@example.com";
    cleanup_test_owner(&pool, test_email).await;

    let (token, _) = create_verified_session_with_owner_id(&pool, test_email, "Test User").await;

    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    // Push spec without version
    let spec = json!({
        "name": "TestPod",
        "summary": "Missing version"
    });

    let response = server
        .post("/api/v1/pods")
        .authorization(format!("Token {}", token))
        .json(&spec)
        .await;

    assert_eq!(response.status_code(), StatusCode::UNPROCESSABLE_ENTITY);

    // Clean up
    cleanup_test_owner(&pool, test_email).await;
}

/// Test push is rejected when pushes are disabled
#[tokio::test]
async fn test_push_disabled() {
    let mut test_config = TestConfig::new().await;
    test_config.config.push_allowed = false;

    let pool = create_test_pool().await;

    let test_email = "test_push_disabled@example.com";
    cleanup_test_owner(&pool, test_email).await;

    let (token, _) = create_verified_session_with_owner_id(&pool, test_email, "Test User").await;

    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    let spec = create_test_spec("TestPod", "1.0.0");

    let response = server
        .post("/api/v1/pods")
        .authorization(format!("Token {}", token))
        .json(&spec)
        .await;

    assert_eq!(response.status_code(), StatusCode::SERVICE_UNAVAILABLE);

    // Clean up
    cleanup_test_owner(&pool, test_email).await;
}

/// Test push allowed for specific owner when pushes are disabled
#[tokio::test]
async fn test_push_allowed_for_specific_owner() {
    let mut test_config = TestConfig::new().await;
    let pool = create_test_pool().await;

    let test_email = "test_allowed_owner@example.com";
    cleanup_test_owner(&pool, test_email).await;

    let (token, owner_id) = create_verified_session_with_owner_id(&pool, test_email, "Test User").await;

    // Disable pushes but allow for this specific owner
    test_config.config.push_allowed = false;
    test_config.config.push_allow_owner_id = Some(owner_id);

    // Mock GitHub API
    Mock::given(method("PUT"))
        .and(path_regex(r"/repos/.*/contents/.*"))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({
            "commit": {
                "sha": "testsha123"
            }
        })))
        .mount(&test_config.mock_github)
        .await;

    Mock::given(method("GET"))
        .and(path_regex(r"/repos/.*/contents/.*"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&test_config.mock_github)
        .await;

    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    let spec = create_test_spec("AllowedOwnerPod", "1.0.0");

    let response = server
        .post("/api/v1/pods")
        .authorization(format!("Token {}", token))
        .json(&spec)
        .await;

    // Should succeed or at least not be service unavailable
    assert_ne!(response.status_code(), StatusCode::SERVICE_UNAVAILABLE);

    // Clean up
    cleanup_test_pod(&pool, "AllowedOwnerPod").await;
    cleanup_test_owner(&pool, test_email).await;
}

/// Test deprecating a pod you don't own is forbidden
#[tokio::test]
async fn test_deprecate_not_owner() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;

    let owner_email = "test_deprecate_owner@example.com";
    let other_email = "test_deprecate_other@example.com";
    let pod_name = "DeprecateNotOwner";

    cleanup_test_pod(&pool, pod_name).await;
    cleanup_test_owner(&pool, owner_email).await;
    cleanup_test_owner(&pool, other_email).await;

    let (_, owner_id) = create_verified_session_with_owner_id(&pool, owner_email, "Owner").await;
    let (other_token, _) = create_verified_session_with_owner_id(&pool, other_email, "Other").await;

    // Create pod owned by owner
    let pod = sqlx::query_as::<_, (i32,)>(
        "INSERT INTO pods (name, normalized_name, deleted, created_at, updated_at)
         VALUES ($1, LOWER($1), false, NOW(), NOW())
         RETURNING id",
    )
    .bind(pod_name)
    .fetch_one(&pool)
    .await
    .unwrap();

    sqlx::query("INSERT INTO owners_pods (owner_id, pod_id) VALUES ($1, $2)")
        .bind(owner_id)
        .bind(pod.0)
        .execute(&pool)
        .await
        .unwrap();

    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    // Try to deprecate as non-owner
    let response = server
        .patch(&format!("/api/v1/pods/{}/deprecated", pod_name))
        .authorization(format!("Token {}", other_token))
        .json(&json!({}))
        .await;

    assert_eq!(response.status_code(), StatusCode::FORBIDDEN);

    // Clean up
    cleanup_test_pod(&pool, pod_name).await;
    cleanup_test_owner(&pool, owner_email).await;
    cleanup_test_owner(&pool, other_email).await;
}

/// Test deleting a version you don't own is forbidden
#[tokio::test]
async fn test_delete_version_not_owner() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;

    let owner_email = "test_delete_owner@example.com";
    let other_email = "test_delete_other@example.com";
    let pod_name = "DeleteNotOwner";

    cleanup_test_pod(&pool, pod_name).await;
    cleanup_test_owner(&pool, owner_email).await;
    cleanup_test_owner(&pool, other_email).await;

    let (_, owner_id) = create_verified_session_with_owner_id(&pool, owner_email, "Owner").await;
    let (other_token, _) = create_verified_session_with_owner_id(&pool, other_email, "Other").await;

    // Create pod owned by owner
    let pod = sqlx::query_as::<_, (i32,)>(
        "INSERT INTO pods (name, normalized_name, deleted, created_at, updated_at)
         VALUES ($1, LOWER($1), false, NOW(), NOW())
         RETURNING id",
    )
    .bind(pod_name)
    .fetch_one(&pool)
    .await
    .unwrap();

    sqlx::query("INSERT INTO owners_pods (owner_id, pod_id) VALUES ($1, $2)")
        .bind(owner_id)
        .bind(pod.0)
        .execute(&pool)
        .await
        .unwrap();

    sqlx::query(
        "INSERT INTO pod_versions (pod_id, name, deleted, created_at, updated_at)
         VALUES ($1, '1.0.0', false, NOW(), NOW())",
    )
    .bind(pod.0)
    .execute(&pool)
    .await
    .unwrap();

    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    // Try to delete as non-owner
    let response = server
        .delete(&format!("/api/v1/pods/{}/1.0.0", pod_name))
        .authorization(format!("Token {}", other_token))
        .await;

    assert_eq!(response.status_code(), StatusCode::FORBIDDEN);

    // Clean up
    cleanup_test_pod(&pool, pod_name).await;
    cleanup_test_owner(&pool, owner_email).await;
    cleanup_test_owner(&pool, other_email).await;
}

/// Test deleting an already deleted version
#[tokio::test]
async fn test_delete_already_deleted_version() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;

    let test_email = "test_already_deleted@example.com";
    let pod_name = "AlreadyDeletedPod";

    cleanup_test_pod(&pool, pod_name).await;
    cleanup_test_owner(&pool, test_email).await;

    let (token, owner_id) = create_verified_session_with_owner_id(&pool, test_email, "Test User").await;

    // Create pod with deleted version
    let pod = sqlx::query_as::<_, (i32,)>(
        "INSERT INTO pods (name, normalized_name, deleted, created_at, updated_at)
         VALUES ($1, LOWER($1), false, NOW(), NOW())
         RETURNING id",
    )
    .bind(pod_name)
    .fetch_one(&pool)
    .await
    .unwrap();

    sqlx::query("INSERT INTO owners_pods (owner_id, pod_id) VALUES ($1, $2)")
        .bind(owner_id)
        .bind(pod.0)
        .execute(&pool)
        .await
        .unwrap();

    sqlx::query(
        "INSERT INTO pod_versions (pod_id, name, deleted, created_at, updated_at)
         VALUES ($1, '1.0.0', true, NOW(), NOW())",
    )
    .bind(pod.0)
    .execute(&pool)
    .await
    .unwrap();

    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    let response = server
        .delete(&format!("/api/v1/pods/{}/1.0.0", pod_name))
        .authorization(format!("Token {}", token))
        .await;

    assert_eq!(response.status_code(), StatusCode::UNPROCESSABLE_ENTITY);

    // Clean up
    cleanup_test_pod(&pool, pod_name).await;
    cleanup_test_owner(&pool, test_email).await;
}
