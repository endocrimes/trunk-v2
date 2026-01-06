use sqlx::PgPool;

use crate::db::models::PodVersion;
use crate::error::AppResult;

/// Get all versions for a pod
pub async fn for_pod(pool: &PgPool, pod_id: i32) -> AppResult<Vec<PodVersion>> {
    let versions = sqlx::query_as::<_, PodVersion>(
        r#"SELECT id, pod_id, name, deleted, created_at, updated_at
           FROM pod_versions
           WHERE pod_id = $1
           ORDER BY created_at ASC"#,
    )
    .bind(pod_id)
    .fetch_all(pool)
    .await?;

    Ok(versions)
}

/// Get published versions for a pod (not deleted and has commits)
pub async fn published_for_pod(pool: &PgPool, pod_id: i32) -> AppResult<Vec<PodVersion>> {
    let versions = sqlx::query_as::<_, PodVersion>(
        r#"SELECT pv.id, pv.pod_id, pv.name, pv.deleted, pv.created_at, pv.updated_at
           FROM pod_versions pv
           WHERE pv.pod_id = $1
             AND pv.deleted = false
             AND EXISTS (SELECT 1 FROM commits c WHERE c.pod_version_id = pv.id)
           ORDER BY pv.created_at ASC"#,
    )
    .bind(pod_id)
    .fetch_all(pool)
    .await?;

    Ok(versions)
}

/// Find a specific version by pod_id and version name
pub async fn find_by_pod_and_name(
    pool: &PgPool,
    pod_id: i32,
    version_name: &str,
) -> AppResult<Option<PodVersion>> {
    let version = sqlx::query_as::<_, PodVersion>(
        r#"SELECT id, pod_id, name, deleted, created_at, updated_at
           FROM pod_versions
           WHERE pod_id = $1 AND name = $2"#,
    )
    .bind(pod_id)
    .bind(version_name)
    .fetch_optional(pool)
    .await?;

    Ok(version)
}

/// Find a published version (not deleted, has commits)
pub async fn find_published(
    pool: &PgPool,
    pod_id: i32,
    version_name: &str,
) -> AppResult<Option<PodVersion>> {
    let version = sqlx::query_as::<_, PodVersion>(
        r#"SELECT pv.id, pv.pod_id, pv.name, pv.deleted, pv.created_at, pv.updated_at
           FROM pod_versions pv
           WHERE pv.pod_id = $1
             AND pv.name = $2
             AND pv.deleted = false
             AND EXISTS (SELECT 1 FROM commits c WHERE c.pod_version_id = pv.id)"#,
    )
    .bind(pod_id)
    .bind(version_name)
    .fetch_optional(pool)
    .await?;

    Ok(version)
}

/// Create a new version
pub async fn create(pool: &PgPool, pod_id: i32, version_name: &str) -> AppResult<PodVersion> {
    let version = sqlx::query_as::<_, PodVersion>(
        r#"INSERT INTO pod_versions (pod_id, name, deleted, created_at, updated_at)
           VALUES ($1, $2, false, NOW(), NOW())
           RETURNING id, pod_id, name, deleted, created_at, updated_at"#,
    )
    .bind(pod_id)
    .bind(version_name)
    .fetch_one(pool)
    .await?;

    Ok(version)
}

/// Mark a version as deleted
pub async fn mark_deleted(pool: &PgPool, version_id: i32) -> AppResult<()> {
    sqlx::query(
        r#"UPDATE pod_versions SET deleted = true, updated_at = NOW() WHERE id = $1"#,
    )
    .bind(version_id)
    .execute(pool)
    .await?;

    Ok(())
}

/// Check if a version is published (has commits and not deleted)
pub async fn is_published(pool: &PgPool, version_id: i32) -> AppResult<bool> {
    let row: Option<(i32,)> = sqlx::query_as(
        r#"SELECT 1 FROM pod_versions pv
           WHERE pv.id = $1
             AND pv.deleted = false
             AND EXISTS (SELECT 1 FROM commits c WHERE c.pod_version_id = pv.id)"#,
    )
    .bind(version_id)
    .fetch_optional(pool)
    .await?;

    Ok(row.is_some())
}

/// Get the latest published version for a pod
pub async fn latest_published(pool: &PgPool, pod_id: i32) -> AppResult<Option<PodVersion>> {
    let version = sqlx::query_as::<_, PodVersion>(
        r#"SELECT pv.id, pv.pod_id, pv.name, pv.deleted, pv.created_at, pv.updated_at
           FROM pod_versions pv
           WHERE pv.pod_id = $1
             AND pv.deleted = false
             AND EXISTS (SELECT 1 FROM commits c WHERE c.pod_version_id = pv.id)
           ORDER BY pv.created_at DESC
           LIMIT 1"#,
    )
    .bind(pod_id)
    .fetch_optional(pool)
    .await?;

    Ok(version)
}

/// List versions with pagination
pub async fn list_paginated(pool: &PgPool, page: i64, per_page: i64) -> AppResult<Vec<PodVersion>> {
    let offset = (page - 1) * per_page;

    let versions = sqlx::query_as::<_, PodVersion>(
        r#"SELECT id, pod_id, name, deleted, created_at, updated_at
           FROM pod_versions
           ORDER BY created_at DESC
           LIMIT $1 OFFSET $2"#,
    )
    .bind(per_page)
    .bind(offset)
    .fetch_all(pool)
    .await?;

    Ok(versions)
}
