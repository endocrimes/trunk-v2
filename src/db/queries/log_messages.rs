use sqlx::PgPool;

use crate::db::models::{LogLevel, LogMessage};
use crate::error::AppResult;

/// Get log messages for a version
pub async fn for_version(pool: &PgPool, version_id: i32) -> AppResult<Vec<LogMessage>> {
    let logs = sqlx::query_as::<_, LogMessage>(
        r#"SELECT id, pod_version_id, owner_id, level, message, data, reference,
                  created_at, updated_at
           FROM log_messages
           WHERE pod_version_id = $1
           ORDER BY created_at ASC"#,
    )
    .bind(version_id)
    .fetch_all(pool)
    .await?;

    Ok(logs)
}

/// Create a new log message
pub async fn create(
    pool: &PgPool,
    version_id: Option<i32>,
    owner_id: Option<i32>,
    level: LogLevel,
    message: &str,
    data: Option<&str>,
    reference: Option<&str>,
) -> AppResult<LogMessage> {
    let log = sqlx::query_as::<_, LogMessage>(
        r#"INSERT INTO log_messages
           (pod_version_id, owner_id, level, message, data, reference, created_at, updated_at)
           VALUES ($1, $2, $3, $4, $5, $6, NOW(), NOW())
           RETURNING id, pod_version_id, owner_id, level, message, data, reference,
                     created_at, updated_at"#,
    )
    .bind(version_id)
    .bind(owner_id)
    .bind(level.to_string())
    .bind(message)
    .bind(data)
    .bind(reference)
    .fetch_one(pool)
    .await?;

    Ok(log)
}

/// List log messages with pagination
pub async fn list_paginated(pool: &PgPool, page: i64, per_page: i64) -> AppResult<Vec<LogMessage>> {
    let offset = (page - 1) * per_page;

    let logs = sqlx::query_as::<_, LogMessage>(
        r#"SELECT id, pod_version_id, owner_id, level, message, data, reference,
                  created_at, updated_at
           FROM log_messages
           ORDER BY created_at DESC
           LIMIT $1 OFFSET $2"#,
    )
    .bind(per_page)
    .bind(offset)
    .fetch_all(pool)
    .await?;

    Ok(logs)
}
