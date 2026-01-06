use std::env;

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub host: String,
    pub port: u16,
    pub environment: Environment,

    pub github: GitHubConfig,
    pub smtp: SmtpConfig,
    pub slack_dispute_token: Option<String>,

    pub admin_password_hash: String,
    pub push_allowed: bool,
    pub push_allow_owner_id: Option<i32>,

    pub minimum_cocoapods_version: String,
    pub webhooks_enabled: bool,
    pub outgoing_hook_path: Option<String>,
    pub incoming_hook_path: Option<String>,

    pub rate_limit_enabled: bool,
    pub hourly_rate_limit: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Environment {
    Development,
    Test,
    Production,
}

#[derive(Debug, Clone)]
pub struct GitHubConfig {
    pub repo: String,
    pub username: String,
    pub email: String,
    pub token: String,
}

#[derive(Debug, Clone)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        dotenvy::dotenv().ok();

        Ok(Self {
            database_url: env::var("DATABASE_URL")
                .unwrap_or_else(|_| "postgres://localhost/trunk_cocoapods_org_development".into()),
            host: env::var("HOST").unwrap_or_else(|_| "0.0.0.0".into()),
            port: env::var("PORT")
                .unwrap_or_else(|_| "4567".into())
                .parse()?,
            environment: match env::var("RACK_ENV")
                .unwrap_or_else(|_| "development".into())
                .as_str()
            {
                "production" => Environment::Production,
                "test" => Environment::Test,
                _ => Environment::Development,
            },

            github: GitHubConfig {
                repo: env::var("GH_REPO").unwrap_or_else(|_| "CocoaPods/Specs".into()),
                username: env::var("GH_USERNAME").unwrap_or_default(),
                email: env::var("GH_EMAIL").unwrap_or_default(),
                token: env::var("GH_TOKEN").unwrap_or_default(),
            },

            smtp: SmtpConfig {
                host: env::var("SMTP_HOST").unwrap_or_else(|_| "smtp.sendgrid.net".into()),
                port: env::var("SMTP_PORT")
                    .unwrap_or_else(|_| "587".into())
                    .parse()?,
                username: env::var("SENDGRID_USERNAME").unwrap_or_default(),
                password: env::var("SENDGRID_PASSWORD").unwrap_or_default(),
            },

            slack_dispute_token: env::var("SLACK_DISPUTE_TOKEN").ok(),

            admin_password_hash: env::var("TRUNK_APP_ADMIN_PASSWORD").unwrap_or_default(),
            push_allowed: env::var("TRUNK_APP_PUSH_ALLOWED").unwrap_or_default() == "true",
            push_allow_owner_id: env::var("TRUNK_PUSH_ALLOW_OWNER_ID")
                .ok()
                .and_then(|s| s.parse().ok()),

            minimum_cocoapods_version: env::var("TRUNK_MINIMUM_COCOAPODS_VERSION")
                .unwrap_or_else(|_| "1.0.0".into()),

            webhooks_enabled: env::var("WEBHOOKS_ENABLED").unwrap_or_default() == "true",
            outgoing_hook_path: env::var("OUTGOING_HOOK_PATH").ok(),
            incoming_hook_path: env::var("INCOMING_HOOK_PATH").ok(),

            rate_limit_enabled: env::var("RATE_LIMIT_ENABLED").unwrap_or_default() == "true",
            hourly_rate_limit: env::var("HOURLY_RATE_LIMIT")
                .unwrap_or_else(|_| "100".into())
                .parse()?,
        })
    }

    pub fn is_production(&self) -> bool {
        self.environment == Environment::Production
    }

    pub fn is_test(&self) -> bool {
        self.environment == Environment::Test
    }
}
