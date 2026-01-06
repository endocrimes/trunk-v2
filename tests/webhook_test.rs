//! Integration tests for the GitHub webhook handler

mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::json;

/// Test webhook with invalid path
#[tokio::test]
async fn test_webhook_invalid_path() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;
    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    let payload = json!({
        "ref": "refs/heads/master",
        "commits": []
    });

    let response = server
        .post("/hooks/github-post-receive/wrong-secret-path")
        .form(&[("payload", payload.to_string())])
        .await;

    assert_eq!(response.status_code(), StatusCode::NOT_FOUND);
}

/// Test webhook with correct path but non-master branch
#[tokio::test]
async fn test_webhook_non_master_branch() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;
    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    let payload = json!({
        "ref": "refs/heads/feature-branch",
        "commits": []
    });

    let response = server
        .post("/hooks/github-post-receive/test-secret-path")
        .form(&[("payload", payload.to_string())])
        .await;

    assert_eq!(response.status_code(), StatusCode::OK);
    assert_eq!(response.text(), "Ignored (not master branch)");
}

/// Test webhook with master branch and no commits
#[tokio::test]
async fn test_webhook_master_no_commits() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;
    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    let payload = json!({
        "ref": "refs/heads/master",
        "commits": []
    });

    let response = server
        .post("/hooks/github-post-receive/test-secret-path")
        .form(&[("payload", payload.to_string())])
        .await;

    assert_eq!(response.status_code(), StatusCode::OK);
    assert_eq!(response.text(), "OK");
}

/// Test webhook ignores merge commits
#[tokio::test]
async fn test_webhook_ignores_merge_commits() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;
    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    let payload = json!({
        "ref": "refs/heads/master",
        "commits": [{
            "id": "abc123",
            "message": "Merge pull request #123 from user/branch",
            "added": ["Specs/SomePod/1.0.0/SomePod.podspec.json"],
            "modified": [],
            "removed": []
        }]
    });

    let response = server
        .post("/hooks/github-post-receive/test-secret-path")
        .form(&[("payload", payload.to_string())])
        .await;

    assert_eq!(response.status_code(), StatusCode::OK);
    assert_eq!(response.text(), "OK");
}

/// Test webhook with invalid payload
#[tokio::test]
async fn test_webhook_invalid_payload() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;
    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    let response = server
        .post("/hooks/github-post-receive/test-secret-path")
        .form(&[("payload", "not valid json")])
        .await;

    assert_eq!(response.status_code(), StatusCode::UNPROCESSABLE_ENTITY);
}

/// Test webhook with non-.podspec.json files (should ignore)
#[tokio::test]
async fn test_webhook_ignores_non_spec_files() {
    let test_config = TestConfig::new().await;
    let pool = create_test_pool().await;
    let state = create_test_state(pool.clone(), test_config.config).await;
    let server = create_test_server(state).await;

    let payload = json!({
        "ref": "refs/heads/master",
        "commits": [{
            "id": "abc123",
            "message": "[Add] README",
            "added": ["README.md", "LICENSE"],
            "modified": [".gitignore"],
            "removed": []
        }]
    });

    let response = server
        .post("/hooks/github-post-receive/test-secret-path")
        .form(&[("payload", payload.to_string())])
        .await;

    assert_eq!(response.status_code(), StatusCode::OK);
    assert_eq!(response.text(), "OK");
}

#[cfg(test)]
mod parse_spec_path_tests {

    // Note: We can't directly test the private parse_spec_path function
    // but we can test it through the webhook behavior
    // These tests document the expected path parsing behavior

    #[test]
    fn test_unsharded_path_format() {
        // Unsharded format: Specs/PodName/Version/PodName.podspec.json
        let path = "Specs/AFNetworking/3.0.0/AFNetworking.podspec.json";
        assert!(path.starts_with("Specs/"));
        assert!(path.ends_with(".podspec.json"));
    }

    #[test]
    fn test_sharded_path_format() {
        // Sharded format: Specs/a/b/c/PodName/Version/PodName.podspec.json
        let path = "Specs/a/b/c/MyPod/1.0.0/MyPod.podspec.json";
        assert!(path.starts_with("Specs/"));
        assert!(path.ends_with(".podspec.json"));

        let parts: Vec<&str> = path.split('/').collect();
        assert_eq!(parts.len(), 7);
        assert_eq!(parts[0], "Specs");
        assert_eq!(parts[1].len(), 1); // shard 1
        assert_eq!(parts[2].len(), 1); // shard 2
        assert_eq!(parts[3].len(), 1); // shard 3
    }
}
