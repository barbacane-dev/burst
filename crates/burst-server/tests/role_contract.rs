//! The spec's `x-burst-roles` is enforced by Burst (ADR-020): every operation
//! that lists roles answers a caller holding none of them 403, before it reads
//! a path, a query or a body.

mod common;

use std::collections::BTreeMap;

use axum::http::StatusCode;
use common::TestApp;
use serde_json::{Value, json};

/// Each role-gated operation: method, path and the roles that may call it.
fn role_gated_operations() -> Vec<(String, String, Vec<String>)> {
    let yaml = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../specs/burst-api.yaml"),
    )
    .expect("read burst-api.yaml");
    let doc: Value = serde_saphyr::from_str(&yaml).expect("parse spec");
    let mut operations = Vec::new();
    for (path, item) in doc["paths"].as_object().expect("paths") {
        for (method, operation) in item.as_object().expect("path item") {
            let Some(roles) = operation.get("x-burst-roles").and_then(Value::as_array) else {
                continue;
            };
            let roles = roles
                .iter()
                .map(|r| r.as_str().expect("a role name").to_string())
                .collect();
            operations.push((method.to_uppercase(), path.clone(), roles));
        }
    }
    operations
}

/// `path` with each `{parameter}` replaced by an identifier its pattern admits.
fn concrete(path: &str) -> String {
    let uuid = burst_core::id::new_id();
    let ids: BTreeMap<&str, String> = [
        ("userId", burst_core::id::format_user_id(uuid)),
        ("botId", burst_core::id::format_user_id(uuid)),
        ("channelId", burst_core::id::format_channel_id(uuid)),
        ("webhookId", burst_core::id::format_webhook_id(uuid)),
        ("exportId", burst_core::id::format_export_id(uuid)),
        ("invitationId", burst_core::id::format_invitation_id(uuid)),
        ("bindingId", format!("gb_{uuid}")),
        ("keyId", format!("key_{uuid}")),
        ("emojiId", uuid.to_string()),
    ]
    .into_iter()
    .collect();
    let mut out = path.to_string();
    for (name, id) in &ids {
        out = out.replace(&format!("{{{name}}}"), id);
    }
    assert!(
        !out.contains('{'),
        "no identifier for a parameter of {path}"
    );
    out
}

#[sqlx::test(migrations = "../../migrations")]
async fn every_role_gated_operation_refuses_other_roles(pool: sqlx::PgPool) {
    let app = TestApp::new(pool);
    let operations = role_gated_operations();
    assert!(
        operations.len() >= 40,
        "only {} operations list roles",
        operations.len()
    );

    let mut admitted = Vec::new();
    for (method, path, roles) in &operations {
        for caller in ["member", "integrator"] {
            if roles.iter().any(|r| r == caller) {
                continue;
            }
            let claims = json!({ "sub": caller, "preferred_username": caller }).to_string();
            let body = matches!(method.as_str(), "POST" | "PUT" | "PATCH").then(|| json!({}));
            let (status, _) = app
                .request_with_headers(
                    method,
                    &concrete(path),
                    caller,
                    &[
                        ("x-auth-claims", &claims),
                        ("x-auth-consumer-groups", caller),
                    ],
                    body,
                )
                .await;
            if status != StatusCode::FORBIDDEN {
                admitted.push(format!("{method} {path} as {caller}: {status}"));
            }
        }
    }
    assert!(
        admitted.is_empty(),
        "role-gated operations that did not answer 403:\n{}",
        admitted.join("\n")
    );
}

/// A group named in `auth.admin_groups` reaches an admin operation, and the
/// literal `admin` group no longer does once other names are configured.
#[sqlx::test(migrations = "../../migrations")]
async fn the_admin_groups_decide_who_reaches_admin_operations(pool: sqlx::PgPool) {
    let app = TestApp::new(pool).with_role_groups(&["chat-admins"], &["chat-bots"]);
    let claims = |sub: &str| json!({ "sub": sub, "preferred_username": sub }).to_string();

    let (status, body) = app
        .request_with_headers(
            "GET",
            "/api/admin/users",
            "kim",
            &[
                ("x-auth-claims", &claims("kim")),
                ("x-auth-consumer-groups", "dev, chat-admins"),
            ],
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (status, _) = app
        .request_with_headers(
            "GET",
            "/api/admin/users",
            "lee",
            &[
                ("x-auth-claims", &claims("lee")),
                ("x-auth-consumer-groups", "admin"),
            ],
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, body) = app
        .request_with_headers(
            "GET",
            "/api/admin/bots",
            "max",
            &[
                ("x-auth-claims", &claims("max")),
                ("x-auth-consumer-groups", "chat-bots"),
            ],
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}
