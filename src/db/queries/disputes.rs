use sqlx::PgPool;

use crate::db::models::{Dispute, DisputeWithClaimer};
use crate::error::AppResult;

/// Find a dispute by ID
pub async fn find_by_id(pool: &PgPool, id: i32) -> AppResult<Option<Dispute>> {
    let dispute = sqlx::query_as::<_, Dispute>(
        r#"SELECT id, claimer_id, message, settled, created_at, updated_at
           FROM disputes WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;

    Ok(dispute)
}

/// Find a dispute with claimer information
pub async fn find_with_claimer(pool: &PgPool, id: i32) -> AppResult<Option<DisputeWithClaimer>> {
    let dispute = sqlx::query_as::<_, DisputeWithClaimer>(
        r#"SELECT d.id, o.email as claimer_email, o.name as claimer_name,
                  d.message, d.settled, d.created_at
           FROM disputes d
           INNER JOIN owners o ON d.claimer_id = o.id
           WHERE d.id = $1"#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;

    Ok(dispute)
}

/// Create a new dispute
pub async fn create(pool: &PgPool, claimer_id: i32, message: &str) -> AppResult<Dispute> {
    let dispute = sqlx::query_as::<_, Dispute>(
        r#"INSERT INTO disputes (claimer_id, message, settled, created_at, updated_at)
           VALUES ($1, $2, false, NOW(), NOW())
           RETURNING id, claimer_id, message, settled, created_at, updated_at"#,
    )
    .bind(claimer_id)
    .bind(message)
    .fetch_one(pool)
    .await?;

    Ok(dispute)
}

/// Mark a dispute as settled
pub async fn settle(pool: &PgPool, dispute_id: i32) -> AppResult<Dispute> {
    let dispute = sqlx::query_as::<_, Dispute>(
        r#"UPDATE disputes SET settled = true, updated_at = NOW()
           WHERE id = $1
           RETURNING id, claimer_id, message, settled, created_at, updated_at"#,
    )
    .bind(dispute_id)
    .fetch_one(pool)
    .await?;

    Ok(dispute)
}

/// List disputes with pagination and optional filter
pub async fn list_paginated(
    pool: &PgPool,
    page: i64,
    per_page: i64,
    settled_filter: Option<bool>,
) -> AppResult<Vec<DisputeWithClaimer>> {
    let offset = (page - 1) * per_page;

    let disputes = if let Some(settled) = settled_filter {
        sqlx::query_as::<_, DisputeWithClaimer>(
            r#"SELECT d.id, o.email as claimer_email, o.name as claimer_name,
                      d.message, d.settled, d.created_at
               FROM disputes d
               INNER JOIN owners o ON d.claimer_id = o.id
               WHERE d.settled = $1
               ORDER BY d.created_at DESC
               LIMIT $2 OFFSET $3"#,
        )
        .bind(settled)
        .bind(per_page)
        .bind(offset)
        .fetch_all(pool)
        .await?
    } else {
        sqlx::query_as::<_, DisputeWithClaimer>(
            r#"SELECT d.id, o.email as claimer_email, o.name as claimer_name,
                      d.message, d.settled, d.created_at
               FROM disputes d
               INNER JOIN owners o ON d.claimer_id = o.id
               ORDER BY d.created_at DESC
               LIMIT $1 OFFSET $2"#,
        )
        .bind(per_page)
        .bind(offset)
        .fetch_all(pool)
        .await?
    };

    Ok(disputes)
}
