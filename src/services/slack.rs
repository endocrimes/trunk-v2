use reqwest::Client;
use serde::Serialize;

pub struct SlackService {
    client: Client,
    webhook_url: String,
}

#[derive(Serialize)]
struct SlackMessage {
    attachments: Vec<SlackAttachment>,
}

#[derive(Serialize)]
struct SlackAttachment {
    fallback: String,
    pretext: String,
    color: String,
    fields: Vec<SlackField>,
}

#[derive(Serialize)]
struct SlackField {
    title: String,
    value: String,
    short: bool,
}

impl SlackService {
    pub fn new(token: &str) -> Self {
        Self {
            client: Client::new(),
            webhook_url: format!(
                "https://cocoapods.slack.com/services/hooks/incoming-webhook?token={}",
                token
            ),
        }
    }

    /// Notify Slack of a new dispute
    pub async fn notify_new_dispute(
        &self,
        dispute_id: i32,
        claimer_name: &str,
        claimer_email: &str,
        message: &str,
    ) {
        let link = format!("https://trunk.cocoapods.org/manage/disputes/{}", dispute_id);

        let slack_message = SlackMessage {
            attachments: vec![SlackAttachment {
                fallback: format!("New dispute on trunk [Urgent]: <{}>", link),
                pretext: format!("There's a new dispute on trunk [Urgent]: <{}>", link),
                color: "warning".into(),
                fields: vec![SlackField {
                    title: format!("Dispute by {} ({})", claimer_name, claimer_email),
                    value: message.to_string(),
                    short: false,
                }],
            }],
        };

        // Fire and forget - we don't want to fail the main operation if Slack fails
        let _ = self
            .client
            .post(&self.webhook_url)
            .json(&slack_message)
            .send()
            .await;
    }

    /// Notify Slack that a dispute was resolved
    pub async fn notify_resolved_dispute(
        &self,
        dispute_id: i32,
        claimer_name: &str,
        claimer_email: &str,
    ) {
        let link = format!("https://trunk.cocoapods.org/manage/disputes/{}", dispute_id);

        let slack_message = SlackMessage {
            attachments: vec![SlackAttachment {
                fallback: format!("Dispute resolved: <{}>", link),
                pretext: format!("A dispute has been resolved: <{}>", link),
                color: "good".into(),
                fields: vec![SlackField {
                    title: format!("Dispute by {} ({})", claimer_name, claimer_email),
                    value: "Marked as settled".into(),
                    short: false,
                }],
            }],
        };

        let _ = self
            .client
            .post(&self.webhook_url)
            .json(&slack_message)
            .send()
            .await;
    }
}
