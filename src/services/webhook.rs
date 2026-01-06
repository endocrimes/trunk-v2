use chrono::Utc;
use reqwest::Client;
use serde::Serialize;
use std::time::Duration;

pub struct WebhookService {
    client: Client,
    urls: Vec<String>,
    enabled: bool,
}

#[derive(Serialize)]
struct WebhookPayload {
    #[serde(rename = "type")]
    payload_type: String,
    action: String,
    timestamp: String,
    pod: String,
    version: String,
    commit: String,
    data_url: String,
}

impl WebhookService {
    pub fn new(outgoing_hook_path: Option<&str>, enabled: bool) -> Self {
        let urls = if let Some(path) = outgoing_hook_path {
            vec![
                format!("http://metrics.cocoapods.org/hooks/trunk/{}", path),
                format!(
                    "https://cocoapods-metadata-service.herokuapp.com/webhook/hooks/trunk/{}",
                    path
                ),
            ]
        } else {
            vec![]
        };

        let client = Client::builder()
            .timeout(Duration::from_secs(2))
            .build()
            .expect("Failed to create webhook client");

        Self {
            client,
            urls,
            enabled,
        }
    }

    /// Notify that a pod was created
    pub async fn pod_created(
        &self,
        pod_name: &str,
        version: &str,
        commit_sha: &str,
        data_url: &str,
    ) {
        self.send_webhook("pod", "create", pod_name, version, commit_sha, data_url)
            .await;
    }

    /// Notify that a version was created
    pub async fn version_created(
        &self,
        pod_name: &str,
        version: &str,
        commit_sha: &str,
        data_url: &str,
    ) {
        self.send_webhook("version", "create", pod_name, version, commit_sha, data_url)
            .await;
    }

    /// Notify that a spec was updated
    pub async fn spec_updated(
        &self,
        pod_name: &str,
        version: &str,
        commit_sha: &str,
        data_url: &str,
    ) {
        self.send_webhook("spec", "update", pod_name, version, commit_sha, data_url)
            .await;
    }

    async fn send_webhook(
        &self,
        payload_type: &str,
        action: &str,
        pod_name: &str,
        version: &str,
        commit_sha: &str,
        data_url: &str,
    ) {
        if !self.enabled || self.urls.is_empty() {
            return;
        }

        let payload = WebhookPayload {
            payload_type: payload_type.to_string(),
            action: action.to_string(),
            timestamp: Utc::now().to_rfc3339(),
            pod: pod_name.to_string(),
            version: version.to_string(),
            commit: commit_sha.to_string(),
            data_url: data_url.to_string(),
        };

        // Fire and forget to all webhook URLs
        for url in &self.urls {
            let client = self.client.clone();
            let url = url.clone();
            let payload = serde_json::to_string(&payload).unwrap();

            tokio::spawn(async move {
                let _ = client
                    .post(&url)
                    .header("Content-Type", "application/json")
                    .body(payload)
                    .send()
                    .await;
            });
        }
    }
}
