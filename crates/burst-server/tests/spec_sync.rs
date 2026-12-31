//! Validates that Rust response structs stay in sync with the OpenAPI spec.
//!
//! These tests serialize example instances of each response type and compare
//! the resulting JSON field names against the properties declared in
//! `specs/burst-api.yaml`. Any field present in one but not the other fails
//! the test, catching drift between spec and code at compile-time.
//!
//! No database or network required — runs with `cargo test`.

use std::collections::{BTreeSet, HashMap};

use serde::Serialize;
use serde_json::Value;

// ── OpenAPI spec helpers ────────────────────────────────────────────────────

struct SpecSchema {
    properties: BTreeSet<String>,
    required: BTreeSet<String>,
}

fn load_spec_schemas() -> HashMap<String, SpecSchema> {
    let yaml = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../specs/burst-api.yaml"),
    )
    .expect("failed to read burst-api.yaml");

    let doc: Value = serde_saphyr::from_str(&yaml).expect("failed to parse spec");

    let schemas = doc["components"]["schemas"]
        .as_object()
        .expect("no components/schemas in spec");

    schemas
        .keys()
        .map(|name| (name.clone(), resolve_schema(schemas, &schemas[name])))
        .collect()
}

/// A schema's properties and required fields, with those of its `allOf`
/// members, each a `$ref` to another schema or written in place.
fn resolve_schema(schemas: &serde_json::Map<String, Value>, schema: &Value) -> SpecSchema {
    let mut properties: BTreeSet<String> = schema["properties"]
        .as_object()
        .map(|p| p.keys().cloned().collect())
        .unwrap_or_default();
    let mut required: BTreeSet<String> = schema["required"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    for member in schema["allOf"].as_array().into_iter().flatten() {
        let member = match member["$ref"].as_str() {
            Some(reference) => {
                let name = reference
                    .strip_prefix("#/components/schemas/")
                    .unwrap_or_else(|| panic!("unsupported $ref {reference}"));
                &schemas[name]
            }
            None => member,
        };
        let resolved = resolve_schema(schemas, member);
        properties.extend(resolved.properties);
        required.extend(resolved.required);
    }
    SpecSchema {
        properties,
        required,
    }
}

/// Compare JSON field names from a serialized Rust struct against the spec schema.
fn assert_fields_match<T: Serialize>(type_name: &str, spec_name: &str, example: &T) {
    let schemas = load_spec_schemas();
    let spec = schemas
        .get(spec_name)
        .unwrap_or_else(|| panic!("schema '{spec_name}' not found in spec"));

    let json = serde_json::to_value(example).expect("failed to serialize");
    let rust_fields: BTreeSet<String> = json
        .as_object()
        .expect("expected JSON object")
        .keys()
        .cloned()
        .collect();

    // Fields in spec but missing from Rust
    let missing_from_rust: BTreeSet<_> = spec.required.difference(&rust_fields).collect();
    assert!(
        missing_from_rust.is_empty(),
        "{type_name}: required spec fields missing from Rust struct: {missing_from_rust:?}"
    );

    // Fields in Rust but not in spec at all
    let extra_in_rust: BTreeSet<_> = rust_fields.difference(&spec.properties).collect();
    assert!(
        extra_in_rust.is_empty(),
        "{type_name}: Rust struct has fields not in spec: {extra_in_rust:?}"
    );
}

// ── Example builders (all fields populated so they appear in JSON) ──────────

use burst_server::api::attachments::AttachmentResponse;
use burst_server::api::channels::{
    ChannelMemberResponse, ChannelResponse, MessageResponse, ReactionResponse,
};
use burst_server::api::search::SearchResultResponse;
use burst_server::api::users::{DoNotDisturbResponse, ScheduleBody, UserResponse};

fn example_user_response() -> UserResponse {
    UserResponse {
        id: "usr_00000000-0000-0000-0000-000000000001".into(),
        username: "alice".into(),
        display_name: "Alice".into(),
        email: Some("alice@example.com".into()),
        avatar_url: Some("https://example.com/avatar.png".into()),
        role: "member".into(),
        status: "online".into(),
        status_text: Some("Hello".into()),
        status_emoji: Some("👋".into()),
        status_expires_at: Some("2026-01-02T00:00:00+00:00".into()),
        do_not_disturb_until: Some("2026-01-02T00:00:00+00:00".into()),
        is_bot: false,
        created_at: "2026-01-01T00:00:00Z".into(),
    }
}

fn example_channel_response() -> ChannelResponse {
    ChannelResponse {
        id: "ch_00000000-0000-0000-0000-000000000010".into(),
        kind: "public".into(),
        name: Some("general".into()),
        slug: Some("general".into()),
        topic: Some("General chat".into()),
        description: Some("The general channel".into()),
        created_by: "usr_00000000-0000-0000-0000-000000000001".into(),
        is_archived: false,
        is_readonly: false,
        unread_count: 0,
        created_at: "2026-01-01T00:00:00Z".into(),
        updated_at: "2026-01-01T00:00:00Z".into(),
        notify: Some("all".into()),
    }
}

fn example_channel_member_response() -> ChannelMemberResponse {
    ChannelMemberResponse {
        user_id: "usr_00000000-0000-0000-0000-000000000001".into(),
        role: "member".into(),
        joined_at: "2026-01-01T00:00:00Z".into(),
        binding_id: Some("gb_00000000-0000-0000-0000-000000000020".into()),
    }
}

fn example_message_response() -> MessageResponse {
    MessageResponse {
        id: "msg_00000000-0000-0000-0000-000000000100".into(),
        channel_id: "ch_00000000-0000-0000-0000-000000000010".into(),
        user_id: "usr_00000000-0000-0000-0000-000000000001".into(),
        thread_id: Some("msg_00000000-0000-0000-0000-000000000099".into()),
        content: "Hello, world!".into(),
        edited_at: Some("2026-01-01T01:00:00Z".into()),
        deleted_at: Some("2026-01-01T02:00:00Z".into()),
        reply_count: 0,
        reactions: vec![ReactionResponse {
            emoji: "👍".into(),
            count: 1,
            user_ids: vec!["usr_00000000-0000-0000-0000-000000000001".into()],
        }],
        attachments: vec![],
        created_at: "2026-01-01T00:00:00Z".into(),
    }
}

fn example_reaction_count() -> ReactionResponse {
    ReactionResponse {
        emoji: "👍".into(),
        count: 1,
        user_ids: vec!["usr_00000000-0000-0000-0000-000000000001".into()],
    }
}

// ── Tests ────────────────────────────────────────────────────────────────────

#[test]
fn do_not_disturb_matches_spec() {
    let schedule = ScheduleBody {
        start: "22:00".into(),
        end: "07:00".into(),
        days: vec!["mon".into()],
        time_zone: "Europe/Paris".into(),
    };
    assert_fields_match("ScheduleBody", "DoNotDisturbSchedule", &schedule);
    let response = DoNotDisturbResponse {
        snooze_until: Some("2026-01-02T00:00:00+00:00".into()),
        schedule: Some(schedule),
        quiet_until: Some("2026-01-02T00:00:00+00:00".into()),
    };
    assert_fields_match("DoNotDisturbResponse", "DoNotDisturb", &response);
}

#[test]
fn auth_tokens_match_spec() {
    let example = burst_server::auth::local::Tokens {
        access_token: "header.payload.signature".into(),
        token_type: "Bearer",
        expires_in: 900,
        refresh_token: Some("burst_rt_".into()),
        refresh_token_expires_in: 604_800,
        device_token: Some("burst_dv_".into()),
    };
    assert_fields_match("Tokens", "AuthTokens", &example);
}

fn example_invitation() -> burst_server::api::admin::InvitationResponse {
    burst_server::api::admin::InvitationResponse {
        id: "inv_00000000-0000-0000-0000-000000000050".into(),
        role: "member".into(),
        note: Some("for Dana".into()),
        created_by: Some("usr_00000000-0000-0000-0000-000000000001".into()),
        created_at: "2026-12-28T15:00:00Z".into(),
        expires_at: "2026-12-29T15:00:00Z".into(),
    }
}

#[test]
fn invitation_matches_spec() {
    assert_fields_match("InvitationResponse", "Invitation", &example_invitation());
}

#[test]
fn created_invitation_matches_spec() {
    let example = burst_server::api::admin::CreatedInvitationResponse {
        invitation: example_invitation(),
        token: "burst_inv_".into(),
    };
    assert_fields_match("CreatedInvitationResponse", "CreatedInvitation", &example);
}

#[test]
fn invitation_summary_matches_spec() {
    let example = burst_server::api::auth::InvitationSummary {
        role: "member".into(),
        expires_at: "2026-12-29T15:00:00Z".into(),
    };
    assert_fields_match("InvitationSummary", "InvitationSummary", &example);
}

#[test]
fn push_key_matches_spec() {
    let example = burst_server::api::push::PushKeyResponse {
        public_key: "B".repeat(87),
    };
    assert_fields_match("PushKeyResponse", "PushKey", &example);
}

#[test]
fn push_subscription_matches_spec() {
    let example = burst_server::api::push::PushSubscriptionResponse {
        id: "psub_0193a5e0-7c1a-7000-8000-000000000070".into(),
        device: "Firefox on macOS".into(),
        created_at: "2026-12-30T15:00:00Z".into(),
    };
    assert_fields_match("PushSubscriptionResponse", "PushSubscription", &example);
}

#[test]
fn bootstrap_status_matches_spec() {
    let example = burst_server::api::auth::BootstrapStatus { available: true };
    assert_fields_match("BootstrapStatus", "BootstrapStatus", &example);
}

#[test]
fn export_response_matches_spec() {
    let example = burst_server::api::admin::ExportResponse {
        id: "exp_00000000-0000-0000-0000-000000000001".into(),
        scope: "channel".into(),
        channel_id: Some("ch_00000000-0000-0000-0000-000000000010".into()),
        status: "completed".into(),
        requested_by: "usr_00000000-0000-0000-0000-000000000001".into(),
        size_bytes: Some(1024),
        error: Some("interrupted".into()),
        created_at: "2026-01-01T00:00:00Z".into(),
        completed_at: Some("2026-01-01T00:01:00Z".into()),
    };
    assert_fields_match("ExportResponse", "Export", &example);
}

#[test]
fn user_response_matches_spec() {
    assert_fields_match("UserResponse", "User", &example_user_response());
}

#[test]
fn channel_response_matches_spec() {
    assert_fields_match("ChannelResponse", "Channel", &example_channel_response());
}

#[test]
fn channel_member_response_matches_spec() {
    assert_fields_match(
        "ChannelMemberResponse",
        "ChannelMember",
        &example_channel_member_response(),
    );
}

#[test]
fn message_response_matches_spec() {
    assert_fields_match("MessageResponse", "Message", &example_message_response());
}

#[test]
fn reaction_count_matches_spec() {
    assert_fields_match(
        "ReactionResponse",
        "ReactionCount",
        &example_reaction_count(),
    );
}

fn example_attachment_response() -> AttachmentResponse {
    AttachmentResponse {
        id: "att_00000000-0000-0000-0000-000000000200".into(),
        file_name: "report.pdf".into(),
        file_size: 1024,
        content_type: "application/pdf".into(),
        metadata: serde_json::json!({}),
        created_at: "2026-01-01T00:00:00Z".into(),
    }
}

fn example_search_result_response() -> SearchResultResponse {
    SearchResultResponse {
        id: "msg_00000000-0000-0000-0000-000000000300".into(),
        channel_id: "ch_00000000-0000-0000-0000-000000000010".into(),
        user_id: "usr_00000000-0000-0000-0000-000000000001".into(),
        thread_id: Some("msg_00000000-0000-0000-0000-000000000099".into()),
        content: "matching content".into(),
        headline: "<mark>matching</mark> content".into(),
        created_at: "2026-01-01T00:00:00Z".into(),
        // Set, so the field is serialised and checked against the spec.
        matched_file: Some("q3-report.pdf".into()),
    }
}

#[test]
fn attachment_response_matches_spec() {
    assert_fields_match(
        "AttachmentResponse",
        "Attachment",
        &example_attachment_response(),
    );
}

#[test]
fn search_result_response_matches_spec() {
    assert_fields_match(
        "SearchResultResponse",
        "SearchResult",
        &example_search_result_response(),
    );
}

#[test]
fn limits_response_matches_spec() {
    let example = burst_server::api::limits::LimitsResponse {
        max_file_size: 20 * 1024 * 1024,
        max_files_per_message: 10,
        max_message_size: 25 * 1024 * 1024,
    };
    assert_fields_match("LimitsResponse", "Limits", &example);
}

/// `GET /api/version` reports the API this build implements; it must be the
/// spec's own version, or a client checking compatibility is told wrong.
#[test]
fn the_reported_api_version_is_the_specs() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../specs/burst-api.yaml");
    let yaml = std::fs::read_to_string(&path).expect("failed to read spec");
    let doc: Value = serde_saphyr::from_str(&yaml).expect("failed to parse spec");
    assert_eq!(
        doc["info"]["version"].as_str(),
        Some(burst_server::api::version::API_VERSION),
        "change API_VERSION with info.version"
    );
}

/// Every resource a declarative client manages (ADR-017) is marked with
/// `x-burst-resource` on its operations. Each can be read; one that can be
/// created can be deleted; read, update and delete share one item path below
/// the collection it is created in; and each role uses its method. A gap fails
/// here, in Burst's CI, rather than in the provider generated from the spec.
#[test]
fn every_manageable_resource_has_a_complete_set_of_operations() {
    use std::collections::BTreeMap;

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../specs/burst-api.yaml");
    let yaml = std::fs::read_to_string(&path).expect("failed to read spec");
    let doc: Value = serde_saphyr::from_str(&yaml).expect("failed to parse spec");

    let methods: HashMap<&str, &[&str]> = HashMap::from([
        ("create", &["post"][..]),
        ("read", &["get"][..]),
        ("update", &["patch", "put"][..]),
        ("delete", &["delete"][..]),
        ("list", &["get"][..]),
    ]);
    let mut problems = Vec::new();
    // resource name -> operation role -> (method, path)
    let mut resources: BTreeMap<String, BTreeMap<String, (String, String)>> = BTreeMap::new();
    for (path, item) in doc["paths"].as_object().expect("paths") {
        for (method, operation) in item.as_object().expect("path item") {
            let Some(mark) = operation.get("x-burst-resource") else {
                continue;
            };
            let name = mark["name"].as_str().expect("x-burst-resource.name");
            let role = mark["operation"]
                .as_str()
                .expect("x-burst-resource.operation");
            match methods.get(role) {
                None => problems.push(format!("{method} {path}: unknown operation `{role}`")),
                Some(allowed) if !allowed.contains(&method.as_str()) => problems.push(format!(
                    "{method} {path}: `{role}` of {name} must be {}",
                    allowed.join(" or ")
                )),
                Some(_) => {}
            }
            let previous = resources
                .entry(name.to_string())
                .or_default()
                .insert(role.to_string(), (method.clone(), path.clone()));
            if previous.is_some() {
                problems.push(format!("{name} declares `{role}` twice"));
            }
        }
    }
    assert!(
        !resources.is_empty(),
        "no operation is marked x-burst-resource"
    );

    for (name, ops) in &resources {
        let path_of = |role: &str| ops.get(role).map(|(_, p)| p.as_str());
        let Some(item) = path_of("read") else {
            problems.push(format!("{name} cannot be read"));
            continue;
        };
        if ops.contains_key("create") && !ops.contains_key("delete") {
            problems.push(format!("{name} can be created but not deleted"));
        }
        for role in ["update", "delete"] {
            if let Some(other) = path_of(role)
                && other != item
            {
                problems.push(format!("{name}: `{role}` is at {other}, `read` at {item}"));
            }
        }
        if let Some(collection) = path_of("create") {
            if !item.starts_with(&format!("{collection}/")) {
                problems.push(format!("{name}: {item} is not below {collection}"));
            }
            if let Some(list) = path_of("list")
                && list != collection
            {
                problems.push(format!("{name}: listed at {list}, created at {collection}"));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
