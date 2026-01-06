use sqlx::PgPool;

use crate::db::models::Session;
use crate::error::AppResult;

/// Find a valid, verified session by token
pub async fn with_token(pool: &PgPool, token: &str) -> AppResult<Option<Session>> {
    let session = sqlx::query_as::<_, Session>(
        r#"SELECT id, owner_id, token, verification_token, verified, valid_until,
                  created_from_ip, description, created_at, updated_at
           FROM sessions
           WHERE token = $1 AND verified = true AND valid_until > NOW()"#,
    )
    .bind(token)
    .fetch_optional(pool)
    .await?;

    Ok(session)
}

/// Find a valid session by verification token (for email verification)
pub async fn with_verification_token(pool: &PgPool, token: &str) -> AppResult<Option<Session>> {
    let session = sqlx::query_as::<_, Session>(
        r#"SELECT id, owner_id, token, verification_token, verified, valid_until,
                  created_from_ip, description, created_at, updated_at
           FROM sessions
           WHERE verification_token = $1 AND valid_until > NOW()"#,
    )
    .bind(token)
    .fetch_optional(pool)
    .await?;

    Ok(session)
}

/// Create a new session
pub async fn create(
    pool: &PgPool,
    owner_id: i32,
    created_from_ip: &str,
    description: Option<&str>,
) -> AppResult<Session> {
    let token = Session::generate_token();
    let verification_token = Session::generate_token();
    let valid_until = Session::prolonged_valid_until();

    let session = sqlx::query_as::<_, Session>(
        r#"INSERT INTO sessions
           (owner_id, token, verification_token, verified, valid_until, created_from_ip, description, created_at, updated_at)
           VALUES ($1, $2, $3, false, $4, $5, $6, NOW(), NOW())
           RETURNING id, owner_id, token, verification_token, verified, valid_until,
                     created_from_ip, description, created_at, updated_at"#,
    )
    .bind(owner_id)
    .bind(token)
    .bind(verification_token)
    .bind(valid_until)
    .bind(created_from_ip)
    .bind(description)
    .fetch_one(pool)
    .await?;

    Ok(session)
}

/// Verify a session (mark as verified, clear verification token)
pub async fn verify(pool: &PgPool, session_id: i32) -> AppResult<Session> {
    let session = sqlx::query_as::<_, Session>(
        r#"UPDATE sessions
           SET verified = true, verification_token = NULL, updated_at = NOW()
           WHERE id = $1
           RETURNING id, owner_id, token, verification_token, verified, valid_until,
                     created_from_ip, description, created_at, updated_at"#,
    )
    .bind(session_id)
    .fetch_one(pool)
    .await?;

    Ok(session)
}

/// Prolong a session's validity
pub async fn prolong(pool: &PgPool, session_id: i32) -> AppResult<()> {
    let new_valid_until = Session::prolonged_valid_until();

    sqlx::query(
        r#"UPDATE sessions SET valid_until = $1, updated_at = NOW() WHERE id = $2"#,
    )
    .bind(new_valid_until)
    .bind(session_id)
    .execute(pool)
    .await?;

    Ok(())
}

/// Get all sessions for an owner
pub async fn for_owner(pool: &PgPool, owner_id: i32) -> AppResult<Vec<Session>> {
    let sessions = sqlx::query_as::<_, Session>(
        r#"SELECT id, owner_id, token, verification_token, verified, valid_until,
                  created_from_ip, description, created_at, updated_at
           FROM sessions
           WHERE owner_id = $1
           ORDER BY created_at DESC"#,
    )
    .bind(owner_id)
    .fetch_all(pool)
    .await?;

    Ok(sessions)
}

/// Delete inactive sessions for an owner (not current session)
pub async fn delete_inactive(pool: &PgPool, owner_id: i32, current_session_id: i32) -> AppResult<u64> {
    let result = sqlx::query(
        r#"DELETE FROM sessions
           WHERE owner_id = $1
             AND id != $2
             AND (verified = false OR valid_until <= NOW())"#,
    )
    .bind(owner_id)
    .bind(current_session_id)
    .execute(pool)
    .await?;

    Ok(result.rows_affected())
}

/// Delete all sessions for an owner except current
pub async fn delete_all_except(pool: &PgPool, owner_id: i32, current_session_id: i32) -> AppResult<u64> {
    let result = sqlx::query(
        r#"DELETE FROM sessions WHERE owner_id = $1 AND id != $2"#,
    )
    .bind(owner_id)
    .bind(current_session_id)
    .execute(pool)
    .await?;

    Ok(result.rows_affected())
}
