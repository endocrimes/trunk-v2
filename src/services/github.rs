use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;

use crate::config::GitHubConfig;

pub struct GitHubClient {
    client: Client,
    repo: String,
    token: String,
    committer_name: String,
    committer_email: String,
}

#[derive(Debug, Serialize)]
struct CreateFileRequest {
    message: String,
    content: String,
    branch: String,
    author: Author,
    committer: Author,
    #[serde(skip_serializing_if = "Option::is_none")]
    sha: Option<String>,
}

#[derive(Debug, Serialize)]
struct DeleteFileRequest {
    message: String,
    sha: String,
    branch: String,
    author: Author,
    committer: Author,
}

#[derive(Debug, Serialize, Clone)]
struct Author {
    name: String,
    email: String,
}

#[derive(Debug, Deserialize)]
pub struct CommitResponse {
    pub commit: CommitInfo,
}

#[derive(Debug, Deserialize)]
pub struct CommitInfo {
    pub sha: String,
}

#[derive(Debug, Deserialize)]
struct FileResponse {
    sha: String,
}

#[derive(Debug)]
pub enum GitHubResult {
    Success(CommitResponse),
    FailedOnOurSide { status: u16, body: String },
    FailedOnTheirSide { status: u16, body: String },
    Timeout(String),
}

impl GitHubClient {
    pub fn new(config: &GitHubConfig) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .expect("Failed to create HTTP client");

        Self {
            client,
            repo: config.repo.clone(),
            token: config.token.clone(),
            committer_name: config.username.clone(),
            committer_email: config.email.clone(),
        }
    }

    /// Create or update a file in the repository
    pub async fn create_or_update_file(
        &self,
        path: &str,
        content: &str,
        message: &str,
        author_name: &str,
        author_email: &str,
        update_sha: Option<String>,
    ) -> GitHubResult {
        let url = format!(
            "https://api.github.com/repos/{}/contents/{}",
            self.repo, path
        );

        let request = CreateFileRequest {
            message: message.to_string(),
            content: BASE64.encode(content),
            branch: "master".to_string(),
            author: Author {
                name: author_name.to_string(),
                email: author_email.to_string(),
            },
            committer: Author {
                name: self.committer_name.clone(),
                email: self.committer_email.clone(),
            },
            sha: update_sha,
        };

        self.execute_request(reqwest::Method::PUT, &url, &request)
            .await
    }

    /// Delete a file from the repository
    pub async fn delete_file(
        &self,
        path: &str,
        message: &str,
        author_name: &str,
        author_email: &str,
        sha: &str,
    ) -> GitHubResult {
        let url = format!(
            "https://api.github.com/repos/{}/contents/{}",
            self.repo, path
        );

        let request = DeleteFileRequest {
            message: message.to_string(),
            sha: sha.to_string(),
            branch: "master".to_string(),
            author: Author {
                name: author_name.to_string(),
                email: author_email.to_string(),
            },
            committer: Author {
                name: self.committer_name.clone(),
                email: self.committer_email.clone(),
            },
        };

        self.execute_request(reqwest::Method::DELETE, &url, &request)
            .await
    }

    /// Get the SHA of a file at the given path
    pub async fn get_file_sha(&self, path: &str) -> Option<String> {
        let url = format!(
            "https://api.github.com/repos/{}/contents/{}",
            self.repo, path
        );

        match self
            .client
            .get(&url)
            .bearer_auth(&self.token)
            .header("Accept", "application/vnd.github.v3+json")
            .header("User-Agent", "CocoaPods-Trunk-Service")
            .send()
            .await
        {
            Ok(response) if response.status().is_success() => {
                response.json::<FileResponse>().await.ok().map(|f| f.sha)
            }
            _ => None,
        }
    }

    async fn execute_request<T: Serialize>(&self, method: reqwest::Method, url: &str, body: &T) -> GitHubResult {
        let request = self
            .client
            .request(method, url)
            .bearer_auth(&self.token)
            .header("Accept", "application/vnd.github.v3+json")
            .header("User-Agent", "CocoaPods-Trunk-Service")
            .json(body);

        match request.send().await {
            Ok(response) => {
                let status = response.status().as_u16();
                match status {
                    200..=299 => match response.json::<CommitResponse>().await {
                        Ok(commit) => GitHubResult::Success(commit),
                        Err(e) => GitHubResult::FailedOnOurSide {
                            status,
                            body: e.to_string(),
                        },
                    },
                    400..=499 => {
                        let body = response.text().await.unwrap_or_default();
                        GitHubResult::FailedOnOurSide { status, body }
                    }
                    500..=599 => {
                        let body = response.text().await.unwrap_or_default();
                        GitHubResult::FailedOnTheirSide { status, body }
                    }
                    _ => GitHubResult::FailedOnOurSide {
                        status,
                        body: "Unexpected status code".into(),
                    },
                }
            }
            Err(e) if e.is_timeout() => GitHubResult::Timeout(e.to_string()),
            Err(e) => GitHubResult::FailedOnOurSide {
                status: 0,
                body: e.to_string(),
            },
        }
    }

    /// Get the raw content URL for a file
    pub fn raw_url(&self, sha: &str, path: &str) -> String {
        format!(
            "https://raw.githubusercontent.com/{}/{}/{}",
            self.repo, sha, path
        )
    }
}
