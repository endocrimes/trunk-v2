use sqlx::PgPool;

use crate::db::models::{Owner, Pod, UNCLAIMED_OWNER_EMAIL};
use crate::error::AppResult;

/// Find an owner by ID
pub async fn find_by_id(pool: &PgPool, id: i32) -> AppResult<Option<Owner>> {
    let owner = sqlx::query_as::<_, Owner>(
        r#"SELECT id, email, name, created_at, updated_at, is_verified
           FROM owners WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;

    Ok(owner)
}

/// Find an owner by email (normalized)
pub async fn find_by_email(pool: &PgPool, email: &str) -> AppResult<Option<Owner>> {
    let normalized = Owner::normalize_email(email);

    let owner = sqlx::query_as::<_, Owner>(
        r#"SELECT id, email, name, created_at, updated_at, is_verified
           FROM owners WHERE email = $1"#,
    )
    .bind(normalized)
    .fetch_optional(pool)
    .await?;

    Ok(owner)
}

/// Create a new owner
pub async fn create(pool: &PgPool, email: &str, name: &str) -> AppResult<Owner> {
    let normalized_email = Owner::normalize_email(email);
    let normalized_name = Owner::normalize_name(name);

    let owner = sqlx::query_as::<_, Owner>(
        r#"INSERT INTO owners (email, name, created_at, updated_at)
           VALUES ($1, $2, NOW(), NOW())
           RETURNING id, email, name, created_at, updated_at, is_verified"#,
    )
    .bind(normalized_email)
    .bind(normalized_name)
    .fetch_one(pool)
    .await?;

    Ok(owner)
}

/// Find or create an owner by email
pub async fn find_or_create(pool: &PgPool, email: &str, name: &str) -> AppResult<(Owner, bool)> {
    let normalized_email = Owner::normalize_email(email);
    let normalized_name = Owner::normalize_name(name);

    // Try to find existing
    if let Some(owner) = find_by_email(pool, &normalized_email).await? {
        return Ok((owner, false));
    }

    // Create new
    let owner = sqlx::query_as::<_, Owner>(
        r#"INSERT INTO owners (email, name, created_at, updated_at)
           VALUES ($1, $2, NOW(), NOW())
           RETURNING id, email, name, created_at, updated_at, is_verified"#,
    )
    .bind(normalized_email)
    .bind(normalized_name)
    .fetch_one(pool)
    .await?;

    Ok((owner, true))
}

/// Update owner's name
pub async fn update_name(pool: &PgPool, owner_id: i32, name: &str) -> AppResult<()> {
    let normalized = Owner::normalize_name(name);

    sqlx::query(
        r#"UPDATE owners SET name = $1, updated_at = NOW() WHERE id = $2"#,
    )
    .bind(normalized)
    .bind(owner_id)
    .execute(pool)
    .await?;

    Ok(())
}

/// Get the unclaimed owner (for orphaned pods)
pub async fn unclaimed(pool: &PgPool) -> AppResult<Option<Owner>> {
    find_by_email(pool, UNCLAIMED_OWNER_EMAIL).await
}

/// Get all pods owned by an owner
pub async fn get_pods(pool: &PgPool, owner_id: i32) -> AppResult<Vec<Pod>> {
    let pods = sqlx::query_as::<_, Pod>(
        r#"SELECT p.id, p.name, p.normalized_name, p.deleted, p.created_at, p.updated_at
           FROM pods p
           INNER JOIN owners_pods op ON p.id = op.pod_id
           WHERE op.owner_id = $1 AND p.deleted = false
           ORDER BY p.name ASC"#,
    )
    .bind(owner_id)
    .fetch_all(pool)
    .await?;

    Ok(pods)
}
