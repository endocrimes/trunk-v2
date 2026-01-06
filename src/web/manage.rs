use axum::{
    extract::{Path, Query, State},
    http::{header, StatusCode},
    middleware,
    response::{Html, IntoResponse, Redirect},
    routing::{get, post, put},
    Form, Router,
};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::sync::Arc;

use crate::db::queries;
use crate::AppState;

pub fn router(state: Arc<AppState>) -> Router<Arc<AppState>> {
    Router::new()
        .route("/", get(index))
        .route("/pods", get(list_pods))
        .route("/pods/{name}", get(show_pod))
        .route("/pods/{name}/owners", post(add_owner_to_pod))
        .route("/owners/delete", post(delete_owner_from_pod))
        .route("/versions", get(list_versions))
        .route("/commits", get(list_commits))
        .route("/commits/{id}", get(show_commit))
        .route("/log_messages", get(list_log_messages))
        .route("/disputes", get(list_disputes))
        .route("/disputes/{id}", get(show_dispute))
        .route("/disputes/{id}", put(settle_dispute))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            admin_auth_middleware,
        ))
        .with_state(state)
}

/// Admin authentication middleware
async fn admin_auth_middleware(
    State(state): State<Arc<AppState>>,
    request: axum::http::Request<axum::body::Body>,
    next: middleware::Next,
) -> impl IntoResponse {
    // Extract Basic Auth credentials
    if let Some(auth_header) = request.headers().get(header::AUTHORIZATION) {
        if let Ok(auth_str) = auth_header.to_str() {
            if let Some(credentials) = auth_str.strip_prefix("Basic ") {
                if let Ok(decoded) = BASE64.decode(credentials) {
                    if let Ok(cred_str) = String::from_utf8(decoded) {
                        let parts: Vec<&str> = cred_str.splitn(2, ':').collect();
                        if parts.len() == 2 {
                            let username = parts[0];
                            let password = parts[1];

                            if username == "admin"
                                && verify_admin_password(
                                    password,
                                    &state.config.admin_password_hash,
                                )
                            {
                                return next.run(request).await;
                            }
                        }
                    }
                }
            }
        }
    }

    // Return 401 with WWW-Authenticate header
    (
        StatusCode::UNAUTHORIZED,
        [(
            header::WWW_AUTHENTICATE,
            "Basic realm=\"CocoaPods Trunk Admin\"",
        )],
        "Unauthorized",
    )
        .into_response()
}

fn verify_admin_password(password: &str, expected_hash: &str) -> bool {
    let mut hasher = Sha256::new();
    hasher.update(password.as_bytes());
    let result = hasher.finalize();
    hex::encode(result) == expected_hash.to_lowercase()
}

/// GET / - Redirect to disputes
async fn index() -> impl IntoResponse {
    Redirect::to("/manage/disputes?scope=unsettled")
}

#[derive(Deserialize)]
struct PaginationQuery {
    page: Option<i64>,
    name: Option<String>,
}

/// GET /pods - List pods
async fn list_pods(
    State(state): State<Arc<AppState>>,
    Query(query): Query<PaginationQuery>,
) -> impl IntoResponse {
    let page = query.page.unwrap_or(1);
    let pods = queries::pods::list_paginated(&state.db, page, 50, query.name.as_deref())
        .await
        .unwrap_or_default();

    let pods_html: String = pods
        .iter()
        .map(|p| {
            format!(
                r#"<tr>
                    <td><a href="/manage/pods/{}">{}</a></td>
                    <td>{}</td>
                    <td>{}</td>
                </tr>"#,
                p.name,
                p.name,
                if p.deleted.unwrap_or(false) {
                    "Yes"
                } else {
                    "No"
                },
                p.created_at.format("%Y-%m-%d %H:%M")
            )
        })
        .collect();

    Html(format!(
        r#"<!DOCTYPE html>
<html>
<head>
    <title>Manage - Pods</title>
    <link rel="stylesheet" href="/assets/manage.css">
</head>
<body>
    <nav><a href="/manage">Home</a> | <a href="/manage/pods">Pods</a> | <a href="/manage/disputes">Disputes</a></nav>
    <h1>Pods</h1>
    <form method="GET">
        <input type="text" name="name" placeholder="Search by name" value="{}">
        <button type="submit">Search</button>
    </form>
    <table>
        <thead><tr><th>Name</th><th>Deleted</th><th>Created</th></tr></thead>
        <tbody>{}</tbody>
    </table>
    <div class="pagination">
        {} {}
    </div>
</body>
</html>"#,
        query.name.as_deref().unwrap_or(""),
        pods_html,
        if page > 1 {
            format!(
                r#"<a href="?page={}&name={}">Previous</a>"#,
                page - 1,
                query.name.as_deref().unwrap_or("")
            )
        } else {
            String::new()
        },
        format!(
            r#"<a href="?page={}&name={}">Next</a>"#,
            page + 1,
            query.name.as_deref().unwrap_or("")
        )
    ))
}

/// GET /pods/:name - Show pod details
async fn show_pod(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> impl IntoResponse {
    let pod = match queries::pods::find_by_name(&state.db, &name, true).await {
        Ok(Some(p)) => p,
        _ => return Html("Pod not found".to_string()),
    };

    let owners = queries::pods::get_owners(&state.db, pod.id)
        .await
        .unwrap_or_default();
    let versions = queries::versions::for_pod(&state.db, pod.id)
        .await
        .unwrap_or_default();

    let owners_html: String = owners
        .iter()
        .map(|o| {
            format!(
                r#"<li>{} ({})
                    <form action="/manage/owners/delete" method="POST" style="display:inline">
                        <input type="hidden" name="pod_name" value="{}">
                        <input type="hidden" name="owner_email" value="{}">
                        <button type="submit">Remove</button>
                    </form>
                </li>"#,
                o.name, o.email, pod.name, o.email
            )
        })
        .collect();

    let versions_html: String = versions
        .iter()
        .map(|v| {
            format!(
                r#"<tr><td>{}</td><td>{}</td><td>{}</td></tr>"#,
                v.name,
                if v.deleted { "Yes" } else { "No" },
                v.created_at
                    .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
                    .unwrap_or_else(|| "N/A".to_string())
            )
        })
        .collect();

    Html(format!(
        r#"<!DOCTYPE html>
<html>
<head>
    <title>Manage - {}</title>
    <link rel="stylesheet" href="/assets/manage.css">
</head>
<body>
    <nav><a href="/manage">Home</a> | <a href="/manage/pods">Pods</a> | <a href="/manage/disputes">Disputes</a></nav>
    <h1>{}</h1>
    <p>Deleted: {}</p>
    <h2>Owners</h2>
    <ul>{}</ul>
    <h3>Add Owner</h3>
    <form action="/manage/pods/{}/owners" method="POST">
        <input type="email" name="email" placeholder="owner@example.com" required>
        <button type="submit">Add</button>
    </form>
    <h2>Versions</h2>
    <table>
        <thead><tr><th>Version</th><th>Deleted</th><th>Created</th></tr></thead>
        <tbody>{}</tbody>
    </table>
</body>
</html>"#,
        pod.name,
        pod.name,
        if pod.deleted.unwrap_or(false) {
            "Yes"
        } else {
            "No"
        },
        owners_html,
        pod.name,
        versions_html
    ))
}

#[derive(Deserialize)]
struct AddOwnerForm {
    email: String,
}

/// POST /pods/:name/owners - Add owner to pod
async fn add_owner_to_pod(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Form(form): Form<AddOwnerForm>,
) -> impl IntoResponse {
    let pod = match queries::pods::find_by_name(&state.db, &name, true).await {
        Ok(Some(p)) => p,
        _ => return Redirect::to(&format!("/manage/pods/{}", name)),
    };

    if let Ok(Some(owner)) = queries::owners::find_by_email(&state.db, &form.email).await {
        let _ = queries::pods::add_owner(&state.db, pod.id, owner.id).await;
    }

    Redirect::to(&format!("/manage/pods/{}", name))
}

#[derive(Deserialize)]
struct DeleteOwnerForm {
    pod_name: String,
    owner_email: String,
}

/// POST /owners/delete - Delete owner from pod
async fn delete_owner_from_pod(
    State(state): State<Arc<AppState>>,
    Form(form): Form<DeleteOwnerForm>,
) -> impl IntoResponse {
    let pod = match queries::pods::find_by_name(&state.db, &form.pod_name, true).await {
        Ok(Some(p)) => p,
        _ => return Redirect::to(&format!("/manage/pods/{}", form.pod_name)),
    };

    if let Ok(Some(owner)) = queries::owners::find_by_email(&state.db, &form.owner_email).await {
        let _ = queries::pods::remove_owner(&state.db, pod.id, owner.id).await;
    }

    Redirect::to(&format!("/manage/pods/{}", form.pod_name))
}

/// GET /versions - List versions
async fn list_versions(
    State(state): State<Arc<AppState>>,
    Query(query): Query<PaginationQuery>,
) -> impl IntoResponse {
    let page = query.page.unwrap_or(1);
    let versions = queries::versions::list_paginated(&state.db, page, 50)
        .await
        .unwrap_or_default();

    let versions_html: String = versions
        .iter()
        .map(|v| {
            format!(
                r#"<tr><td>{}</td><td>{}</td><td>{}</td></tr>"#,
                v.name,
                if v.deleted { "Yes" } else { "No" },
                v.created_at
                    .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
                    .unwrap_or_else(|| "N/A".to_string())
            )
        })
        .collect();

    Html(format!(
        r#"<!DOCTYPE html>
<html>
<head><title>Manage - Versions</title><link rel="stylesheet" href="/assets/manage.css"></head>
<body>
    <nav><a href="/manage">Home</a> | <a href="/manage/pods">Pods</a> | <a href="/manage/disputes">Disputes</a></nav>
    <h1>Versions</h1>
    <table>
        <thead><tr><th>Version</th><th>Deleted</th><th>Created</th></tr></thead>
        <tbody>{}</tbody>
    </table>
</body>
</html>"#,
        versions_html
    ))
}

/// GET /commits - List commits
async fn list_commits(
    State(state): State<Arc<AppState>>,
    Query(query): Query<PaginationQuery>,
) -> impl IntoResponse {
    let page = query.page.unwrap_or(1);
    let commits = queries::commits::list_paginated(&state.db, page, 50)
        .await
        .unwrap_or_default();

    let commits_html: String = commits
        .iter()
        .map(|c| {
            format!(
                r#"<tr><td><a href="/manage/commits/{}">{}</a></td><td>{}</td></tr>"#,
                c.id,
                &c.sha[..8],
                c.created_at
                    .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
                    .unwrap_or_else(|| "N/A".to_string())
            )
        })
        .collect();

    Html(format!(
        r#"<!DOCTYPE html>
<html>
<head><title>Manage - Commits</title><link rel="stylesheet" href="/assets/manage.css"></head>
<body>
    <nav><a href="/manage">Home</a> | <a href="/manage/pods">Pods</a> | <a href="/manage/disputes">Disputes</a></nav>
    <h1>Commits</h1>
    <table>
        <thead><tr><th>SHA</th><th>Created</th></tr></thead>
        <tbody>{}</tbody>
    </table>
</body>
</html>"#,
        commits_html
    ))
}

/// GET /commits/:id - Show commit details
async fn show_commit(State(state): State<Arc<AppState>>, Path(id): Path<i32>) -> impl IntoResponse {
    let commit = match queries::commits::find_by_id(&state.db, id).await {
        Ok(Some(c)) => c,
        _ => return Html("Commit not found".to_string()),
    };

    Html(format!(
        r#"<!DOCTYPE html>
<html>
<head><title>Manage - Commit {}</title><link rel="stylesheet" href="/assets/manage.css"></head>
<body>
    <nav><a href="/manage">Home</a> | <a href="/manage/commits">Commits</a></nav>
    <h1>Commit {}</h1>
    <p>SHA: {}</p>
    <p>Created: {}</p>
    <h2>Specification Data</h2>
    <pre>{}</pre>
</body>
</html>"#,
        &commit.sha[..8],
        &commit.sha[..8],
        commit.sha,
        commit
            .created_at
            .map(|dt| dt.format("%Y-%m-%d %H:%M:%S").to_string())
            .unwrap_or_else(|| "N/A".to_string()),
        commit.specification_data
    ))
}

/// GET /log_messages - List log messages
async fn list_log_messages(
    State(state): State<Arc<AppState>>,
    Query(query): Query<PaginationQuery>,
) -> impl IntoResponse {
    let page = query.page.unwrap_or(1);
    let logs = queries::log_messages::list_paginated(&state.db, page, 50)
        .await
        .unwrap_or_default();

    let logs_html: String = logs
        .iter()
        .map(|l| {
            format!(
                r#"<tr><td>{}</td><td>{}</td><td>{}</td></tr>"#,
                l.level,
                l.message,
                l.created_at
                    .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
                    .unwrap_or_else(|| "N/A".to_string())
            )
        })
        .collect();

    Html(format!(
        r#"<!DOCTYPE html>
<html>
<head><title>Manage - Log Messages</title><link rel="stylesheet" href="/assets/manage.css"></head>
<body>
    <nav><a href="/manage">Home</a> | <a href="/manage/pods">Pods</a> | <a href="/manage/disputes">Disputes</a></nav>
    <h1>Log Messages</h1>
    <table>
        <thead><tr><th>Level</th><th>Message</th><th>Created</th></tr></thead>
        <tbody>{}</tbody>
    </table>
</body>
</html>"#,
        logs_html
    ))
}

#[derive(Deserialize)]
struct DisputesQuery {
    page: Option<i64>,
    scope: Option<String>,
}

/// GET /disputes - List disputes
async fn list_disputes(
    State(state): State<Arc<AppState>>,
    Query(query): Query<DisputesQuery>,
) -> impl IntoResponse {
    let page = query.page.unwrap_or(1);
    let settled_filter = match query.scope.as_deref() {
        Some("settled") => Some(true),
        Some("unsettled") => Some(false),
        _ => None,
    };

    let disputes = queries::disputes::list_paginated(&state.db, page, 50, settled_filter)
        .await
        .unwrap_or_default();

    let disputes_html: String = disputes
        .iter()
        .map(|d| {
            format!(
                r#"<tr>
                    <td><a href="/manage/disputes/{}">{}</a></td>
                    <td>{} ({})</td>
                    <td>{}</td>
                    <td>{}</td>
                </tr>"#,
                d.id,
                d.id,
                d.claimer_name,
                d.claimer_email,
                if d.settled.unwrap_or(false) {
                    "Yes"
                } else {
                    "No"
                },
                d.created_at.format("%Y-%m-%d %H:%M")
            )
        })
        .collect();

    Html(format!(
        r#"<!DOCTYPE html>
<html>
<head><title>Manage - Disputes</title><link rel="stylesheet" href="/assets/manage.css"></head>
<body>
    <nav><a href="/manage">Home</a> | <a href="/manage/pods">Pods</a> | <a href="/manage/disputes">Disputes</a></nav>
    <h1>Disputes</h1>
    <p>
        <a href="?scope=unsettled">Unsettled</a> |
        <a href="?scope=settled">Settled</a> |
        <a href="?">All</a>
    </p>
    <table>
        <thead><tr><th>ID</th><th>Claimer</th><th>Settled</th><th>Created</th></tr></thead>
        <tbody>{}</tbody>
    </table>
</body>
</html>"#,
        disputes_html
    ))
}

/// GET /disputes/:id - Show dispute details
async fn show_dispute(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i32>,
) -> impl IntoResponse {
    let dispute = match queries::disputes::find_with_claimer(&state.db, id).await {
        Ok(Some(d)) => d,
        _ => return Html("Dispute not found".to_string()),
    };

    Html(format!(
        r#"<!DOCTYPE html>
<html>
<head><title>Manage - Dispute {}</title><link rel="stylesheet" href="/assets/manage.css"></head>
<body>
    <nav><a href="/manage/">Home</a> | <a href="/manage/disputes">Disputes</a></nav>
    <h1>Dispute #{}</h1>
    <p>Claimer: {} ({})</p>
    <p>Settled: {}</p>
    <p>Created: {}</p>
    <h2>Message</h2>
    <pre>{}</pre>
    {}
</body>
</html>"#,
        dispute.id,
        dispute.id,
        dispute.claimer_name,
        dispute.claimer_email,
        if dispute.settled.unwrap_or(false) {
            "Yes"
        } else {
            "No"
        },
        dispute.created_at.format("%Y-%m-%d %H:%M:%S"),
        dispute.message,
        if !dispute.settled.unwrap_or(false) {
            format!(
                r#"<form action="/manage/disputes/{}" method="POST">
                    <input type="hidden" name="_method" value="PUT">
                    <button type="submit">Mark as Settled</button>
                </form>"#,
                dispute.id
            )
        } else {
            String::new()
        }
    ))
}

/// PUT /disputes/:id - Settle a dispute
async fn settle_dispute(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i32>,
) -> impl IntoResponse {
    if let Ok(dispute) = queries::disputes::settle(&state.db, id).await {
        // Notify Slack
        if let Some(ref slack) = state.slack {
            if let Ok(Some(d)) = queries::disputes::find_with_claimer(&state.db, dispute.id).await {
                slack
                    .notify_resolved_dispute(d.id, &d.claimer_name, &d.claimer_email)
                    .await;
            }
        }
    }

    Redirect::to(&format!("/manage/disputes/{}", id))
}
