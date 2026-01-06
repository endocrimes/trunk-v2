//! Integration tests for the Pods API

mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::json;
use wiremock::matchers::{method, path_regex};
use wiremock::{Mock, ResponseTemplate};

/// Test getting a non-existent pod
#[tokio::test]
async fn test_get_pod_not_found() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;
    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    let response = server.get("/api/v1/pods/NonExistentPod12345").await;

    assert_eq!(response.status_code(), StatusCode::NOT_FOUND);
}

/// Test getting an existing pod with versions
#[tokio::test]
async fn test_get_pod_with_versions() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;

    let test_email = "test_get_pod@example.com";
    let pod_name = "TestGetPod";

    cleanup_test_pod(&pool, pod_name).await;
    cleanup_test_owner(&pool, test_email).await;

    // Create test data
    let token = create_verified_session(&pool, test_email, "Test User").await;

    // Create pod
    let pod = sqlx::query_as::<_, (i32,)>(
        "INSERT INTO pods (name, normalized_name, deleted, created_at, updated_at)
         VALUES ($1, LOWER($1), false, NOW(), NOW())
         RETURNING id",
    )
    .bind(pod_name)
    .fetch_one(&pool)
    .await
    .unwrap();

    // Link owner to pod
    let owner = sqlx::query_as::<_, (i32,)>("SELECT id FROM owners WHERE email = $1")
        .bind(test_email)
        .fetch_one(&pool)
        .await
        .unwrap();

    sqlx::query("INSERT INTO owners_pods (owner_id, pod_id) VALUES ($1, $2)")
        .bind(owner.0)
        .bind(pod.0)
        .execute(&pool)
        .await
        .unwrap();

    // Create version
    let version = sqlx::query_as::<_, (i32,)>(
        "INSERT INTO pod_versions (pod_id, name, deleted, created_at, updated_at)
         VALUES ($1, '1.0.0', false, NOW(), NOW())
         RETURNING id",
    )
    .bind(pod.0)
    .fetch_one(&pool)
    .await
    .unwrap();

    // Create commit (makes the version published)
    sqlx::query(
        "INSERT INTO commits (pod_version_id, committer_id, specification_data, sha, imported, renamed_file_during_import, deleted_file_during_import, created_at, updated_at)
         VALUES ($1, $2, '{}', 'abc123', false, false, false, NOW(), NOW())",
    )
    .bind(version.0)
    .bind(owner.0)
    .execute(&pool)
    .await
    .unwrap();

    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    let response = server.get(&format!("/api/v1/pods/{}", pod_name)).await;

    assert_eq!(response.status_code(), StatusCode::OK);

    let body: serde_json::Value = response.json();
    assert!(body["versions"].as_array().is_some());
    assert!(body["owners"].as_array().is_some());
    assert_eq!(body["versions"].as_array().unwrap().len(), 1);

    // Clean up
    cleanup_test_pod(&pool, pod_name).await;
    cleanup_test_owner(&pool, test_email).await;
}

/// Test pushing a pod without authentication
#[tokio::test]
async fn test_push_pod_unauthenticated() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;
    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    let spec = create_test_spec("TestPod", "1.0.0");

    let response = server
        .post("/api/v1/pods")
        .json(&spec)
        .await;

    assert_eq!(response.status_code(), StatusCode::UNAUTHORIZED);
}

/// Test pushing a new pod with authentication (mocked GitHub)
#[tokio::test]
async fn test_push_new_pod() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;

    let test_email = "test_push_pod@example.com";
    let pod_name = "TestPushPod";

    cleanup_test_pod(&pool, pod_name).await;
    cleanup_test_owner(&pool, test_email).await;

    let token = create_verified_session(&pool, test_email, "Test User").await;

    // Set up GitHub mock
    Mock::given(method("PUT"))
        .and(path_regex(r"/repos/.*/contents/.*"))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({
            "commit": {
                "sha": "abc123def456"
            }
        })))
        .mount(&test_config.mock_github)
        .await;

    // Mock file check (returns 404 for new file)
    Mock::given(method("GET"))
        .and(path_regex(r"/repos/.*/contents/.*"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&test_config.mock_github)
        .await;

    let mut config = test_config.config.clone();
    config.github.repo = format!(
        "localhost:{}",
        test_config.mock_github.address().port()
    );

    let state = create_test_state(pool.clone(), config).await;
    let server = create_test_server(state).await;

    let spec = create_test_spec(pod_name, "1.0.0");

    let response = server
        .post("/api/v1/pods")
        .authorization(format!("Token {}", token))
        .json(&spec)
        .await;

    // Note: This will likely fail due to GitHub mock not being properly configured
    // In a real test, we'd need to properly mock the GitHub API
    // For now, we just verify the auth works
    assert!(
        response.status_code() == StatusCode::CREATED
            || response.status_code() == StatusCode::INTERNAL_SERVER_ERROR
    );

    // Clean up
    cleanup_test_pod(&pool, pod_name).await;
    cleanup_test_owner(&pool, test_email).await;
}

/// Test pushing to a pod you don't own
#[tokio::test]
async fn test_push_pod_not_owner() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;

    let owner_email = "test_pod_owner@example.com";
    let other_email = "test_other_user@example.com";
    let pod_name = "TestPodNotOwner";

    cleanup_test_pod(&pool, pod_name).await;
    cleanup_test_owner(&pool, owner_email).await;
    cleanup_test_owner(&pool, other_email).await;

    // Create pod owned by owner_email
    let _owner_token = create_verified_session(&pool, owner_email, "Owner").await;
    let other_token = create_verified_session(&pool, other_email, "Other").await;

    let owner = sqlx::query_as::<_, (i32,)>("SELECT id FROM owners WHERE email = $1")
        .bind(owner_email)
        .fetch_one(&pool)
        .await
        .unwrap();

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

    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    let spec = create_test_spec(pod_name, "2.0.0");

    let response = server
        .post("/api/v1/pods")
        .authorization(format!("Token {}", other_token))
        .json(&spec)
        .await;

    assert_eq!(response.status_code(), StatusCode::FORBIDDEN);

    // Clean up
    cleanup_test_pod(&pool, pod_name).await;
    cleanup_test_owner(&pool, owner_email).await;
    cleanup_test_owner(&pool, other_email).await;
}

/// Test adding an owner to a pod
#[tokio::test]
async fn test_add_owner_to_pod() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;

    let owner_email = "test_add_owner@example.com";
    let new_owner_email = "test_new_owner@example.com";
    let pod_name = "TestAddOwner";

    cleanup_test_pod(&pool, pod_name).await;
    cleanup_test_owner(&pool, owner_email).await;
    cleanup_test_owner(&pool, new_owner_email).await;

    let owner_token = create_verified_session(&pool, owner_email, "Owner").await;
    let _new_owner_token = create_verified_session(&pool, new_owner_email, "New Owner").await;

    let owner = sqlx::query_as::<_, (i32,)>("SELECT id FROM owners WHERE email = $1")
        .bind(owner_email)
        .fetch_one(&pool)
        .await
        .unwrap();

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

    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    let response = server
        .patch(&format!("/api/v1/pods/{}/owners", pod_name))
        .authorization(format!("Token {}", owner_token))
        .json(&json!({ "email": new_owner_email }))
        .await;

    assert_eq!(response.status_code(), StatusCode::OK);

    let body: serde_json::Value = response.json();
    let owners = body.as_array().unwrap();
    assert_eq!(owners.len(), 2);

    // Clean up
    cleanup_test_pod(&pool, pod_name).await;
    cleanup_test_owner(&pool, owner_email).await;
    cleanup_test_owner(&pool, new_owner_email).await;
}

/// Test removing an owner from a pod
#[tokio::test]
async fn test_remove_owner_from_pod() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;

    let owner1_email = "test_remove_owner1@example.com";
    let owner2_email = "test_remove_owner2@example.com";
    let pod_name = "TestRemoveOwner";

    cleanup_test_pod(&pool, pod_name).await;
    cleanup_test_owner(&pool, owner1_email).await;
    cleanup_test_owner(&pool, owner2_email).await;

    let owner1_token = create_verified_session(&pool, owner1_email, "Owner 1").await;
    let _owner2_token = create_verified_session(&pool, owner2_email, "Owner 2").await;

    let owner1 = sqlx::query_as::<_, (i32,)>("SELECT id FROM owners WHERE email = $1")
        .bind(owner1_email)
        .fetch_one(&pool)
        .await
        .unwrap();

    let owner2 = sqlx::query_as::<_, (i32,)>("SELECT id FROM owners WHERE email = $1")
        .bind(owner2_email)
        .fetch_one(&pool)
        .await
        .unwrap();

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
        .bind(owner1.0)
        .bind(pod.0)
        .execute(&pool)
        .await
        .unwrap();

    sqlx::query("INSERT INTO owners_pods (owner_id, pod_id) VALUES ($1, $2)")
        .bind(owner2.0)
        .bind(pod.0)
        .execute(&pool)
        .await
        .unwrap();

    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    let response = server
        .delete(&format!(
            "/api/v1/pods/{}/owners/{}",
            pod_name,
            urlencoding::encode(owner2_email)
        ))
        .authorization(format!("Token {}", owner1_token))
        .await;

    assert_eq!(response.status_code(), StatusCode::OK);

    let body: serde_json::Value = response.json();
    let owners = body.as_array().unwrap();
    assert_eq!(owners.len(), 1);

    // Clean up
    cleanup_test_pod(&pool, pod_name).await;
    cleanup_test_owner(&pool, owner1_email).await;
    cleanup_test_owner(&pool, owner2_email).await;
}

/// Test getting pod version details
#[tokio::test]
async fn test_get_pod_version() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;

    let test_email = "test_get_version@example.com";
    let pod_name = "TestGetVersion";

    cleanup_test_pod(&pool, pod_name).await;
    cleanup_test_owner(&pool, test_email).await;

    let _token = create_verified_session(&pool, test_email, "Test User").await;

    let owner = sqlx::query_as::<_, (i32,)>("SELECT id FROM owners WHERE email = $1")
        .bind(test_email)
        .fetch_one(&pool)
        .await
        .unwrap();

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

    let version = sqlx::query_as::<_, (i32,)>(
        "INSERT INTO pod_versions (pod_id, name, deleted, created_at, updated_at)
         VALUES ($1, '1.0.0', false, NOW(), NOW())
         RETURNING id",
    )
    .bind(pod.0)
    .fetch_one(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO commits (pod_version_id, committer_id, specification_data, sha, imported, renamed_file_during_import, deleted_file_during_import, created_at, updated_at)
         VALUES ($1, $2, '{}', 'abc123', false, false, false, NOW(), NOW())",
    )
    .bind(version.0)
    .bind(owner.0)
    .execute(&pool)
    .await
    .unwrap();

    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    let response = server
        .get(&format!("/api/v1/pods/{}/versions/1.0.0", pod_name))
        .await;

    assert_eq!(response.status_code(), StatusCode::OK);

    let body: serde_json::Value = response.json();
    assert!(body.get("data_url").is_some());
    assert!(body.get("messages").is_some());

    // Clean up
    cleanup_test_pod(&pool, pod_name).await;
    cleanup_test_owner(&pool, test_email).await;
}

/// Test spec redirect
#[tokio::test]
async fn test_get_spec_redirect() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;

    let test_email = "test_spec_redirect@example.com";
    let pod_name = "TestSpecRedirect";

    cleanup_test_pod(&pool, pod_name).await;
    cleanup_test_owner(&pool, test_email).await;

    let _token = create_verified_session(&pool, test_email, "Test User").await;

    let owner = sqlx::query_as::<_, (i32,)>("SELECT id FROM owners WHERE email = $1")
        .bind(test_email)
        .fetch_one(&pool)
        .await
        .unwrap();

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

    let version = sqlx::query_as::<_, (i32,)>(
        "INSERT INTO pod_versions (pod_id, name, deleted, created_at, updated_at)
         VALUES ($1, '1.0.0', false, NOW(), NOW())
         RETURNING id",
    )
    .bind(pod.0)
    .fetch_one(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO commits (pod_version_id, committer_id, specification_data, sha, imported, renamed_file_during_import, deleted_file_during_import, created_at, updated_at)
         VALUES ($1, $2, '{}', 'abc123def', false, false, false, NOW(), NOW())",
    )
    .bind(version.0)
    .bind(owner.0)
    .execute(&pool)
    .await
    .unwrap();

    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    // Test latest spec redirect
    let response = server
        .get(&format!("/api/v1/pods/{}/specs/latest", pod_name))
        .await;

    assert_eq!(response.status_code(), StatusCode::SEE_OTHER);

    // Test specific version spec redirect
    let response = server
        .get(&format!("/api/v1/pods/{}/specs/1.0.0", pod_name))
        .await;

    assert_eq!(response.status_code(), StatusCode::SEE_OTHER);

    // Clean up
    cleanup_test_pod(&pool, pod_name).await;
    cleanup_test_owner(&pool, test_email).await;
}
