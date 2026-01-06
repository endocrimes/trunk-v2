use axum::{
    extract::{Query, State},
    response::{Html, IntoResponse, Redirect},
    routing::{get, post},
    Form, Router,
};
use serde::Deserialize;
use std::sync::Arc;

use crate::db::queries;
use crate::AppState;

pub fn router(state: Arc<AppState>) -> Router<Arc<AppState>> {
    Router::new()
        .route("/", get(index))
        .route("/new", get(new_dispute_form))
        .route("/new", post(validate_new_dispute))
        .route("/", post(create_dispute))
        .route("/thanks", get(thanks))
        .with_state(state)
}

/// GET / - Index page with search form
async fn index() -> impl IntoResponse {
    Html(
        r#"<!DOCTYPE html>
<html>
<head>
    <title>CocoaPods Trunk - Disputes</title>
    <link rel="stylesheet" href="/assets/app.css">
</head>
<body>
    <div class="container">
        <h1>Ownership Disputes</h1>
        <p>If you believe you should be an owner of a pod that you don't currently have access to, you can file a dispute.</p>
        <form action="/disputes/new" method="GET">
            <div class="form-group">
                <label for="pods">Pod name(s) (comma-separated):</label>
                <input type="text" name="pods" id="pods" required>
            </div>
            <div class="form-group">
                <label for="claimer_email">Your email:</label>
                <input type="email" name="claimer_email" id="claimer_email" required>
            </div>
            <button type="submit">Continue</button>
        </form>
    </div>
</body>
</html>"#
            .to_string(),
    )
}

#[derive(Deserialize)]
struct NewDisputeQuery {
    pods: String,
    claimer_email: String,
}

/// GET /new - New dispute form
async fn new_dispute_form(Query(query): Query<NewDisputeQuery>) -> impl IntoResponse {
    Html(format!(
        r#"<!DOCTYPE html>
<html>
<head>
    <title>CocoaPods Trunk - File Dispute</title>
    <link rel="stylesheet" href="/assets/app.css">
</head>
<body>
    <div class="container">
        <h1>File Ownership Dispute</h1>
        <p>Pod(s): <strong>{}</strong></p>
        <p>Your email: <strong>{}</strong></p>
        <form action="/disputes/" method="POST">
            <input type="hidden" name="pods" value="{}">
            <input type="hidden" name="claimer_email" value="{}">
            <div class="form-group">
                <label for="message">Please explain why you should be granted ownership:</label>
                <textarea name="message" id="message" rows="6" required></textarea>
            </div>
            <button type="submit">Submit Dispute</button>
        </form>
    </div>
</body>
</html>"#,
        query.pods, query.claimer_email, query.pods, query.claimer_email
    ))
}

/// POST /new - Validate and redirect to new dispute form
async fn validate_new_dispute(Form(form): Form<NewDisputeQuery>) -> impl IntoResponse {
    Redirect::to(&format!(
        "/disputes/new?pods={}&claimer_email={}",
        urlencoding::encode(&form.pods),
        urlencoding::encode(&form.claimer_email)
    ))
}

#[derive(Deserialize)]
struct CreateDisputeForm {
    pods: String,
    claimer_email: String,
    message: String,
}

/// POST / - Create a new dispute
async fn create_dispute(
    State(state): State<Arc<AppState>>,
    Form(form): Form<CreateDisputeForm>,
) -> axum::response::Response {
    // Find or create the claimer
    let (claimer, _) =
        match queries::owners::find_or_create(&state.db, &form.claimer_email, "Dispute Claimer")
            .await
        {
            Ok(result) => result,
            Err(_) => {
                return Html(
                    r#"<!DOCTYPE html>
<html>
<head><title>Error</title></head>
<body>
    <h1>Error</h1>
    <p>Failed to process your request. Please try again.</p>
</body>
</html>"#
                        .to_string(),
                )
                .into_response()
            }
        };

    // Create the dispute
    let message = format!("Pods: {}\n\n{}", form.pods, form.message);
    match queries::disputes::create(&state.db, claimer.id, &message).await {
        Ok(dispute) => {
            // Notify Slack
            if let Some(ref slack) = state.slack {
                slack
                    .notify_new_dispute(dispute.id, &claimer.name, &claimer.email, &message)
                    .await;
            }
            Redirect::to("/disputes/thanks").into_response()
        }
        Err(_) => Html(
            r#"<!DOCTYPE html>
<html>
<head><title>Error</title></head>
<body>
    <h1>Error</h1>
    <p>Failed to create dispute. Please try again.</p>
</body>
</html>"#
                .to_string(),
        )
        .into_response(),
    }
}

/// GET /thanks - Thank you page
async fn thanks() -> impl IntoResponse {
    Html(
        r#"<!DOCTYPE html>
<html>
<head>
    <title>CocoaPods Trunk - Dispute Filed</title>
    <link rel="stylesheet" href="/assets/app.css">
</head>
<body>
    <div class="container">
        <h1>Thank You</h1>
        <p>Your dispute has been filed. The CocoaPods team will review it and get back to you.</p>
        <p><a href="/disputes/">File another dispute</a></p>
    </div>
</body>
</html>"#
            .to_string(),
    )
}
