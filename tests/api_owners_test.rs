//! Integration tests for the Owners API

mod common;

use axum::http::StatusCode;
use common::*;

/// Test getting owner's pods when owner doesn't exist
#[tokio::test]
async fn test_get_owner_not_found() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;
    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    let response = server
        .get("/api/v1/owners/nonexistent@example.com")
        .await;

    assert_eq!(response.status_code(), StatusCode::NOT_FOUND);
}

/// Test getting owner's pods when owner exists but has no pods
#[tokio::test]
async fn test_get_owner_no_pods() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;

    let test_email = "test_owner_no_pods@example.com";
    cleanup_test_owner(&pool, test_email).await;

    let _token = create_verified_session(&pool, test_email, "Test Owner").await;

    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    let response = server
        .get(&format!(
            "/api/v1/owners/{}",
            urlencoding::encode(test_email)
        ))
        .await;

    assert_eq!(response.status_code(), StatusCode::OK);

    let body: serde_json::Value = response.json();
    assert!(body["pods"].as_array().unwrap().is_empty());

    // Clean up
    cleanup_test_owner(&pool, test_email).await;
}

/// Test getting owner's pods when owner has pods
#[tokio::test]
async fn test_get_owner_with_pods() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;

    let test_email = "test_owner_with_pods@example.com";
    let pod_name1 = "TestOwnerPod1";
    let pod_name2 = "TestOwnerPod2";

    cleanup_test_pod(&pool, pod_name1).await;
    cleanup_test_pod(&pool, pod_name2).await;
    cleanup_test_owner(&pool, test_email).await;

    let _token = create_verified_session(&pool, test_email, "Test Owner").await;

    let owner = sqlx::query_as::<_, (i32,)>("SELECT id FROM owners WHERE email = $1")
        .bind(test_email)
        .fetch_one(&pool)
        .await
        .unwrap();

    // Create two pods
    for pod_name in &[pod_name1, pod_name2] {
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
            .bind(owner.0)
            .bind(pod.0)
            .execute(&pool)
            .await
            .unwrap();
    }

    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    let response = server
        .get(&format!(
            "/api/v1/owners/{}",
            urlencoding::encode(test_email)
        ))
        .await;

    assert_eq!(response.status_code(), StatusCode::OK);

    let body: serde_json::Value = response.json();
    let pods = body["pods"].as_array().unwrap();
    assert_eq!(pods.len(), 2);

    // Clean up
    cleanup_test_pod(&pool, pod_name1).await;
    cleanup_test_pod(&pool, pod_name2).await;
    cleanup_test_owner(&pool, test_email).await;
}

/// Test getting owner by email is case-insensitive
#[tokio::test]
async fn test_get_owner_case_insensitive() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;

    let test_email = "test_case@example.com";
    cleanup_test_owner(&pool, test_email).await;

    let _token = create_verified_session(&pool, test_email, "Test Owner").await;

    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    // Try with uppercase
    let response = server
        .get(&format!(
            "/api/v1/owners/{}",
            urlencoding::encode("TEST_CASE@EXAMPLE.COM")
        ))
        .await;

    assert_eq!(response.status_code(), StatusCode::OK);

    // Clean up
    cleanup_test_owner(&pool, test_email).await;
}

/// Test getting owner doesn't include deleted pods
#[tokio::test]
async fn test_get_owner_excludes_deleted_pods() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;

    let test_email = "test_deleted_pods@example.com";
    let active_pod = "ActivePodTest";
    let deleted_pod = "DeletedPodTest";

    cleanup_test_pod(&pool, active_pod).await;
    cleanup_test_pod(&pool, deleted_pod).await;
    cleanup_test_owner(&pool, test_email).await;

    let _token = create_verified_session(&pool, test_email, "Test Owner").await;

    let owner = sqlx::query_as::<_, (i32,)>("SELECT id FROM owners WHERE email = $1")
        .bind(test_email)
        .fetch_one(&pool)
        .await
        .unwrap();

    // Create active pod
    let active = sqlx::query_as::<_, (i32,)>(
        "INSERT INTO pods (name, normalized_name, deleted, created_at, updated_at)
         VALUES ($1, LOWER($1), false, NOW(), NOW())
         RETURNING id",
    )
    .bind(active_pod)
    .fetch_one(&pool)
    .await
    .unwrap();

    sqlx::query("INSERT INTO owners_pods (owner_id, pod_id) VALUES ($1, $2)")
        .bind(owner.0)
        .bind(active.0)
        .execute(&pool)
        .await
        .unwrap();

    // Create deleted pod
    let deleted = sqlx::query_as::<_, (i32,)>(
        "INSERT INTO pods (name, normalized_name, deleted, created_at, updated_at)
         VALUES ($1, LOWER($1), true, NOW(), NOW())
         RETURNING id",
    )
    .bind(deleted_pod)
    .fetch_one(&pool)
    .await
    .unwrap();

    sqlx::query("INSERT INTO owners_pods (owner_id, pod_id) VALUES ($1, $2)")
        .bind(owner.0)
        .bind(deleted.0)
        .execute(&pool)
        .await
        .unwrap();

    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    let response = server
        .get(&format!(
            "/api/v1/owners/{}",
            urlencoding::encode(test_email)
        ))
        .await;

    assert_eq!(response.status_code(), StatusCode::OK);

    let body: serde_json::Value = response.json();
    let pods = body["pods"].as_array().unwrap();
    assert_eq!(pods.len(), 1);
    assert_eq!(pods[0]["name"], active_pod);

    // Clean up
    cleanup_test_pod(&pool, active_pod).await;
    cleanup_test_pod(&pool, deleted_pod).await;
    cleanup_test_owner(&pool, test_email).await;
}
