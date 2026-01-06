use sqlx::PgPool;

use crate::db::models::{Owner, Pod};
use crate::error::AppResult;

/// Find a pod by exact name (case-sensitive)
pub async fn find_by_name(pool: &PgPool, name: &str, include_deleted: bool) -> AppResult<Option<Pod>> {
    let pod = if include_deleted {
        sqlx::query_as::<_, Pod>(
            r#"SELECT id, name, normalized_name, deleted, created_at, updated_at
               FROM pods WHERE name = $1"#,
        )
        .bind(name)
        .fetch_optional(pool)
        .await?
    } else {
        sqlx::query_as::<_, Pod>(
            r#"SELECT id, name, normalized_name, deleted, created_at, updated_at
               FROM pods WHERE name = $1 AND deleted = false"#,
        )
        .bind(name)
        .fetch_optional(pool)
        .await?
    };

    Ok(pod)
}

/// Find a pod by name that the given owner owns
pub async fn find_by_name_and_owner(
    pool: &PgPool,
    name: &str,
    owner_id: i32,
    include_deleted: bool,
) -> AppResult<Option<Pod>> {
    let pod = find_by_name(pool, name, include_deleted).await?;

    if let Some(ref pod) = pod {
        let row: Option<(i32,)> = sqlx::query_as(
            r#"SELECT 1 FROM owners_pods WHERE owner_id = $1 AND pod_id = $2"#,
        )
        .bind(owner_id)
        .bind(pod.id)
        .fetch_optional(pool)
        .await?;

        if row.is_some() {
            return Ok(Some(pod.clone()));
        }
    }

    Ok(None)
}

/// Get all owners of a pod
pub async fn get_owners(pool: &PgPool, pod_id: i32) -> AppResult<Vec<Owner>> {
    let owners = sqlx::query_as::<_, Owner>(
        r#"SELECT o.id, o.email, o.name, o.created_at, o.updated_at, o.is_verified
           FROM owners o
           INNER JOIN owners_pods op ON o.id = op.owner_id
           WHERE op.pod_id = $1
           ORDER BY o.created_at ASC"#,
    )
    .bind(pod_id)
    .fetch_all(pool)
    .await?;

    Ok(owners)
}

/// Check if an owner owns a pod
pub async fn is_owner(pool: &PgPool, pod_id: i32, owner_id: i32) -> AppResult<bool> {
    let row: Option<(i32,)> = sqlx::query_as(
        r#"SELECT 1 FROM owners_pods WHERE owner_id = $1 AND pod_id = $2"#,
    )
    .bind(owner_id)
    .bind(pod_id)
    .fetch_optional(pool)
    .await?;

    Ok(row.is_some())
}

/// Create a new pod
pub async fn create(pool: &PgPool, name: &str) -> AppResult<Pod> {
    let normalized = Pod::normalize_name(name);

    let pod = sqlx::query_as::<_, Pod>(
        r#"INSERT INTO pods (name, normalized_name, deleted, created_at, updated_at)
           VALUES ($1, $2, false, NOW(), NOW())
           RETURNING id, name, normalized_name, deleted, created_at, updated_at"#,
    )
    .bind(name)
    .bind(normalized)
    .fetch_one(pool)
    .await?;

    Ok(pod)
}

/// Add an owner to a pod
pub async fn add_owner(pool: &PgPool, pod_id: i32, owner_id: i32) -> AppResult<()> {
    sqlx::query(
        r#"INSERT INTO owners_pods (pod_id, owner_id)
           VALUES ($1, $2)
           ON CONFLICT DO NOTHING"#,
    )
    .bind(pod_id)
    .bind(owner_id)
    .execute(pool)
    .await?;

    Ok(())
}

/// Remove an owner from a pod
pub async fn remove_owner(pool: &PgPool, pod_id: i32, owner_id: i32) -> AppResult<bool> {
    let result = sqlx::query(
        r#"DELETE FROM owners_pods WHERE pod_id = $1 AND owner_id = $2"#,
    )
    .bind(pod_id)
    .bind(owner_id)
    .execute(pool)
    .await?;

    Ok(result.rows_affected() > 0)
}

/// Mark a pod as deleted
pub async fn mark_deleted(pool: &PgPool, pod_id: i32) -> AppResult<()> {
    sqlx::query(
        r#"UPDATE pods SET deleted = true, updated_at = NOW() WHERE id = $1"#,
    )
    .bind(pod_id)
    .execute(pool)
    .await?;

    Ok(())
}

/// List pods with pagination and optional name filter
pub async fn list_paginated(
    pool: &PgPool,
    page: i64,
    per_page: i64,
    name_filter: Option<&str>,
) -> AppResult<Vec<Pod>> {
    let offset = (page - 1) * per_page;

    let pods = if let Some(filter) = name_filter {
        let pattern = format!("%{}%", filter);
        sqlx::query_as::<_, Pod>(
            r#"SELECT id, name, normalized_name, deleted, created_at, updated_at
               FROM pods
               WHERE name ILIKE $1
               ORDER BY created_at DESC
               LIMIT $2 OFFSET $3"#,
        )
        .bind(pattern)
        .bind(per_page)
        .bind(offset)
        .fetch_all(pool)
        .await?
    } else {
        sqlx::query_as::<_, Pod>(
            r#"SELECT id, name, normalized_name, deleted, created_at, updated_at
               FROM pods
               ORDER BY created_at DESC
               LIMIT $1 OFFSET $2"#,
        )
        .bind(per_page)
        .bind(offset)
        .fetch_all(pool)
        .await?
    };

    Ok(pods)
}
