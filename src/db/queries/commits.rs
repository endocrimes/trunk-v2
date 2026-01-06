use sqlx::PgPool;

use crate::db::models::Commit;
use crate::error::AppResult;

/// Get commits for a version
pub async fn for_version(pool: &PgPool, version_id: i32) -> AppResult<Vec<Commit>> {
    let commits = sqlx::query_as::<_, Commit>(
        r#"SELECT id, pod_version_id, committer_id, specification_data, sha,
                  imported, renamed_file_during_import, deleted_file_during_import,
                  created_at, updated_at
           FROM commits
           WHERE pod_version_id = $1
           ORDER BY created_at ASC"#,
    )
    .bind(version_id)
    .fetch_all(pool)
    .await?;

    Ok(commits)
}

/// Get the latest commit for a version
pub async fn latest_for_version(pool: &PgPool, version_id: i32) -> AppResult<Option<Commit>> {
    let commit = sqlx::query_as::<_, Commit>(
        r#"SELECT id, pod_version_id, committer_id, specification_data, sha,
                  imported, renamed_file_during_import, deleted_file_during_import,
                  created_at, updated_at
           FROM commits
           WHERE pod_version_id = $1
           ORDER BY created_at DESC
           LIMIT 1"#,
    )
    .bind(version_id)
    .fetch_optional(pool)
    .await?;

    Ok(commit)
}

/// Create a new commit
pub async fn create(
    pool: &PgPool,
    version_id: i32,
    committer_id: i32,
    specification_data: &str,
    sha: &str,
) -> AppResult<Commit> {
    let commit = sqlx::query_as::<_, Commit>(
        r#"INSERT INTO commits
           (pod_version_id, committer_id, specification_data, sha, imported,
            renamed_file_during_import, deleted_file_during_import, created_at, updated_at)
           VALUES ($1, $2, $3, $4, false, false, false, NOW(), NOW())
           RETURNING id, pod_version_id, committer_id, specification_data, sha,
                     imported, renamed_file_during_import, deleted_file_during_import,
                     created_at, updated_at"#,
    )
    .bind(version_id)
    .bind(committer_id)
    .bind(specification_data)
    .bind(sha)
    .fetch_one(pool)
    .await?;

    Ok(commit)
}

/// Create an imported commit (from GitHub webhook)
pub async fn create_imported(
    pool: &PgPool,
    version_id: i32,
    committer_id: i32,
    specification_data: &str,
    sha: &str,
    renamed: bool,
    deleted: bool,
) -> AppResult<Commit> {
    let commit = sqlx::query_as::<_, Commit>(
        r#"INSERT INTO commits
           (pod_version_id, committer_id, specification_data, sha, imported,
            renamed_file_during_import, deleted_file_during_import, created_at, updated_at)
           VALUES ($1, $2, $3, $4, true, $5, $6, NOW(), NOW())
           RETURNING id, pod_version_id, committer_id, specification_data, sha,
                     imported, renamed_file_during_import, deleted_file_during_import,
                     created_at, updated_at"#,
    )
    .bind(version_id)
    .bind(committer_id)
    .bind(specification_data)
    .bind(sha)
    .bind(renamed)
    .bind(deleted)
    .fetch_one(pool)
    .await?;

    Ok(commit)
}

/// Find commit by ID
pub async fn find_by_id(pool: &PgPool, id: i32) -> AppResult<Option<Commit>> {
    let commit = sqlx::query_as::<_, Commit>(
        r#"SELECT id, pod_version_id, committer_id, specification_data, sha,
                  imported, renamed_file_during_import, deleted_file_during_import,
                  created_at, updated_at
           FROM commits WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;

    Ok(commit)
}

/// List commits with pagination
pub async fn list_paginated(pool: &PgPool, page: i64, per_page: i64) -> AppResult<Vec<Commit>> {
    let offset = (page - 1) * per_page;

    let commits = sqlx::query_as::<_, Commit>(
        r#"SELECT id, pod_version_id, committer_id, specification_data, sha,
                  imported, renamed_file_during_import, deleted_file_during_import,
                  created_at, updated_at
           FROM commits
           ORDER BY created_at DESC
           LIMIT $1 OFFSET $2"#,
    )
    .bind(per_page)
    .bind(offset)
    .fetch_all(pool)
    .await?;

    Ok(commits)
}
