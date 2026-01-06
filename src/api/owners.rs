use axum::{
    extract::{Path, State},
    response::IntoResponse,
    routing::get,
    Json, Router,
};
use chrono::NaiveDateTime;
use serde::Serialize;
use std::sync::Arc;

use crate::db::models::PodPublicAttributes;
use crate::db::queries;
use crate::error::ApiError;
use crate::AppState;

pub fn router() -> Router<Arc<AppState>> {
    Router::new().route("/{email}", get(get_owner))
}

#[derive(Serialize)]
struct OwnerResponse {
    email: String,
    name: String,
    created_at: Option<NaiveDateTime>,
    pods: Vec<PodPublicAttributes>,
}

/// GET /:email - Get owner's info and pods
async fn get_owner(
    State(state): State<Arc<AppState>>,
    Path(email): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    let owner = queries::owners::find_by_email(&state.db, &email)
        .await?
        .ok_or_else(|| ApiError::NotFound("Owner not found.".into()))?;

    let pods = queries::owners::get_pods(&state.db, owner.id).await?;

    Ok(Json(OwnerResponse {
        email: owner.email,
        name: owner.name,
        created_at: owner.created_at,
        pods: pods.iter().map(Into::into).collect(),
    }))
}
