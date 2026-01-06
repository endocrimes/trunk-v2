use lettre::{
    message::header::ContentType, transport::smtp::authentication::Credentials, AsyncSmtpTransport,
    AsyncTransport, Message, Tokio1Executor,
};

use crate::config::SmtpConfig;

pub struct EmailService {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from_email: String,
}

impl EmailService {
    pub fn new(config: &SmtpConfig) -> anyhow::Result<Self> {
        let creds = Credentials::new(config.username.clone(), config.password.clone());

        let transport = AsyncSmtpTransport::<Tokio1Executor>::relay(&config.host)?
            .port(config.port)
            .credentials(creds)
            .build();

        Ok(Self {
            transport,
            from_email: "no-reply@cocoapods.org".to_string(),
        })
    }

    /// Send session verification email
    pub async fn send_session_verification(
        &self,
        to_email: &str,
        owner_name: &str,
        confirmation_url: &str,
        is_new_registration: bool,
    ) -> anyhow::Result<()> {
        let subject = if is_new_registration {
            "[CocoaPods] Confirm your registration."
        } else {
            "[CocoaPods] Confirm your session."
        };

        let action = if is_new_registration {
            "complete your registration"
        } else {
            "confirm your session"
        };

        let body = format!(
            r#"Hi {},

Please click the following link to {}:

{}

This link will expire in 128 days.

If you did not request this, please ignore this email.

Best,
The CocoaPods Team"#,
            owner_name, action, confirmation_url
        );

        self.send_email(to_email, subject, &body).await
    }

    /// Send new version notification
    pub async fn send_new_version_notification(
        &self,
        to_email: &str,
        pod_name: &str,
        version: &str,
        deployer_email: &str,
        commit_url: &str,
    ) -> anyhow::Result<()> {
        let subject = format!("[CocoaPods] {}@{} was released.", pod_name, version);

        let body = format!(
            r#"Hello,

{}@{} has been pushed by {} to the CocoaPods specs repository.

You can view the commit at:
{}

If you did not authorize this, please contact support@cocoapods.org immediately.

Best,
The CocoaPods Team"#,
            pod_name, version, deployer_email, commit_url
        );

        self.send_email(to_email, &subject, &body).await
    }

    /// Send deprecation notification
    pub async fn send_deprecation_notification(
        &self,
        to_email: &str,
        pod_name: &str,
        deployer_email: &str,
        in_favor_of: Option<&str>,
    ) -> anyhow::Result<()> {
        let subject = format!("[CocoaPods] {} has been deprecated.", pod_name);

        let favor_msg = in_favor_of
            .map(|name| format!(" in favor of {}", name))
            .unwrap_or_default();

        let body = format!(
            r#"Hello,

{} has been deprecated{} by {}.

If you did not authorize this, please contact support@cocoapods.org immediately.

Best,
The CocoaPods Team"#,
            pod_name, favor_msg, deployer_email
        );

        self.send_email(to_email, &subject, &body).await
    }

    /// Send deletion notification
    pub async fn send_deletion_notification(
        &self,
        to_email: &str,
        pod_name: &str,
        version: &str,
        deployer_email: &str,
    ) -> anyhow::Result<()> {
        let subject = format!("[CocoaPods] {}@{} has been deleted.", pod_name, version);

        let body = format!(
            r#"Hello,

{}@{} has been deleted by {}.

If you did not authorize this, please contact support@cocoapods.org immediately.

Best,
The CocoaPods Team"#,
            pod_name, version, deployer_email
        );

        self.send_email(to_email, &subject, &body).await
    }

    async fn send_email(&self, to: &str, subject: &str, body: &str) -> anyhow::Result<()> {
        let email = Message::builder()
            .from(self.from_email.parse()?)
            .to(to.parse()?)
            .subject(subject)
            .header(ContentType::TEXT_PLAIN)
            .body(body.to_string())?;

        self.transport.send(email).await?;
        Ok(())
    }
}
