//! The web client (ADR-014): its static files, `index.html` for client-side
//! routes, and `/env.js`, the runtime settings it reads at load.

use std::borrow::Cow;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::http::{Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use rust_embed::RustEmbed;

use crate::config::{LocalAccountsConfig, WebConfig};
use crate::error::ApiError;

/// `ui/dist`: compiled in by release builds, read from disk by debug builds.
/// Absent at build time, the binary serves the API alone.
#[derive(RustEmbed)]
#[folder = "../../ui/dist"]
#[allow_missing = true]
struct Embedded;

enum Assets {
    Embedded,
    Dir(PathBuf),
}

impl Assets {
    /// The file at `relative`, a path below the client's root.
    async fn file(&self, relative: &str) -> Option<Cow<'static, [u8]>> {
        if !is_contained(relative) {
            return None;
        }
        match self {
            Assets::Embedded => Embedded::get(relative).map(|f| f.data),
            Assets::Dir(root) => {
                let path = tokio::fs::canonicalize(root.join(relative)).await.ok()?;
                // A symbolic link could otherwise lead out of the root.
                if !path.starts_with(root) {
                    return None;
                }
                tokio::fs::read(path).await.ok().map(Cow::Owned)
            }
        }
    }
}

/// Whether `relative` names a path below the root: no `..`, no root or
/// prefix component, nothing empty.
fn is_contained(relative: &str) -> bool {
    !relative.is_empty()
        && !relative.contains('\\')
        && Path::new(relative)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

#[derive(Clone)]
pub struct Web {
    assets: Arc<Assets>,
    env_js: Arc<str>,
}

impl Web {
    /// The client named by `config`: the files in `root` when it is set, else
    /// the one compiled into the binary. `accounts` tells the client whether
    /// to offer sign-in with a Burst account, and registration.
    pub fn from_config(config: &WebConfig, accounts: &LocalAccountsConfig) -> Result<Self, String> {
        let assets = match &config.root {
            Some(root) => {
                let dir =
                    std::fs::canonicalize(root).map_err(|e| format!("web.root '{root}': {e}"))?;
                if !dir.join("index.html").is_file() {
                    return Err(format!("web.root '{root}' has no index.html"));
                }
                Assets::Dir(dir)
            }
            None => Assets::Embedded,
        };
        Ok(Self {
            assets: Arc::new(assets),
            env_js: render_env_js(config, accounts).into(),
        })
    }

    /// Whether there is a client to serve. Without one, only `/env.js` answers
    /// and every other path outside the API is a 404.
    pub async fn has_client(&self) -> bool {
        self.assets.file("index.html").await.is_some()
    }
}

/// `/env.js` and the client's files. Merge it after the API routes: its
/// fallback takes every path they do not, except under `/api` and `/ws`.
pub fn router(web: Web) -> Router {
    Router::new()
        .route("/env.js", get(env_js))
        .fallback(serve)
        .with_state(web)
}

/// The settings `ui/src/lib/env.ts` reads from `window.__BURST_ENV__`.
/// The values are JSON-encoded, so no setting can end the script early.
fn render_env_js(config: &WebConfig, accounts: &LocalAccountsConfig) -> String {
    let flag = |on: bool| if on { "true" } else { "false" };
    let text = |v: &Option<String>| v.clone().unwrap_or_default();
    let settings = serde_json::json!({
        "OIDC_AUTHORITY": text(&config.oidc_authority),
        "OIDC_CLIENT_ID": text(&config.oidc_client_id),
        "OIDC_REDIRECT_URI": text(&config.oidc_redirect_uri),
        "OIDC_SCOPE": text(&config.oidc_scope),
        "LOCAL_ACCOUNTS": flag(accounts.enabled),
        "OPEN_REGISTRATION": flag(accounts.enabled && accounts.open_registration),
    });
    format!("window.__BURST_ENV__ = {settings};\n")
}

async fn env_js(State(web): State<Web>) -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        web.env_js.to_string(),
    )
        .into_response()
}

async fn serve(State(web): State<Web>, method: Method, uri: Uri) -> Response {
    let path = uri.path();
    if path == "/api" || path.starts_with("/api/") || path == "/ws" {
        return ApiError::NotFound("Route".into()).into_response();
    }
    if method != Method::GET && method != Method::HEAD {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }

    let relative = path.trim_start_matches('/');
    if let Some(data) = web.assets.file(relative).await {
        return file_response(relative, data);
    }
    // A missing script, stylesheet or image is a 404, not the client's page.
    let names_a_file = relative.starts_with("assets/") || Path::new(relative).extension().is_some();
    if !names_a_file && let Some(index) = web.assets.file("index.html").await {
        return file_response("index.html", index);
    }
    StatusCode::NOT_FOUND.into_response()
}

/// Vite names everything under `assets/` by content hash, so those files never
/// change; everything else is revalidated on each load.
fn file_response(name: &str, data: Cow<'static, [u8]>) -> Response {
    let mime = mime_guess::from_path(name).first_or_octet_stream();
    let content_type = match (mime.type_(), mime.subtype().as_str()) {
        (mime_guess::mime::TEXT, _) | (_, "javascript") => format!("{mime}; charset=utf-8"),
        _ => mime.to_string(),
    };
    let cache_control = if name.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    (
        [
            (header::CONTENT_TYPE, content_type.as_str()),
            (header::CACHE_CONTROL, cache_control),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        data.into_owned(),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    struct Client {
        router: Router,
        _dir: tempfile::TempDir,
    }

    /// A client built into a temporary directory, served through `web.root`.
    fn client(config: WebConfig) -> Client {
        let dir = tempfile::tempdir().expect("dir");
        std::fs::create_dir(dir.path().join("assets")).expect("assets");
        std::fs::write(
            dir.path().join("index.html"),
            "<!doctype html><title>Burst</title>",
        )
        .expect("index");
        std::fs::write(dir.path().join("assets/app-1a2b.js"), "console.log(1)").expect("js");
        std::fs::write(dir.path().join("favicon.svg"), "<svg/>").expect("svg");
        std::fs::write(dir.path().join("sw.js"), "// build 1").expect("sw");
        std::fs::write(dir.path().join("manifest.webmanifest"), "{}").expect("manifest");
        let config = WebConfig {
            root: Some(dir.path().to_string_lossy().into_owned()),
            ..config
        };
        Client {
            router: router(
                Web::from_config(&config, &LocalAccountsConfig::default()).expect("web"),
            ),
            _dir: dir,
        }
    }

    async fn get(
        client: &Client,
        method: &str,
        path: &str,
    ) -> (StatusCode, Vec<(String, String)>, String) {
        let response = client
            .router
            .clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(path)
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        let status = response.status();
        let headers = response
            .headers()
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or_default().to_string()))
            .collect();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body");
        (status, headers, String::from_utf8_lossy(&body).into_owned())
    }

    fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
        headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    #[tokio::test]
    async fn the_root_and_client_routes_get_the_index_page() {
        let client = client(WebConfig::default());
        for path in ["/", "/channels/ch_0192", "/settings"] {
            let (status, headers, body) = get(&client, "GET", path).await;
            assert_eq!(status, StatusCode::OK, "{path}");
            assert!(body.contains("<title>Burst</title>"), "{path}");
            assert_eq!(
                header(&headers, "content-type"),
                Some("text/html; charset=utf-8")
            );
            assert_eq!(header(&headers, "cache-control"), Some("no-cache"));
        }
    }

    #[tokio::test]
    async fn hashed_assets_are_cached_for_good_and_other_files_revalidated() {
        let client = client(WebConfig::default());
        let (status, headers, body) = get(&client, "GET", "/assets/app-1a2b.js").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, "console.log(1)");
        assert_eq!(
            header(&headers, "content-type"),
            Some("text/javascript; charset=utf-8")
        );
        assert_eq!(
            header(&headers, "cache-control"),
            Some("public, max-age=31536000, immutable")
        );
        assert_eq!(header(&headers, "x-content-type-options"), Some("nosniff"));

        let (status, headers, _) = get(&client, "GET", "/favicon.svg").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(header(&headers, "cache-control"), Some("no-cache"));
    }

    #[tokio::test]
    async fn the_service_worker_and_the_manifest_are_revalidated_on_each_load() {
        let client = client(WebConfig::default());
        for (path, content_type) in [
            ("/sw.js", "text/javascript; charset=utf-8"),
            ("/manifest.webmanifest", "application/manifest+json"),
        ] {
            let (status, headers, _) = get(&client, "GET", path).await;
            assert_eq!(status, StatusCode::OK, "{path}");
            assert_eq!(
                header(&headers, "content-type"),
                Some(content_type),
                "{path}"
            );
            assert_eq!(
                header(&headers, "cache-control"),
                Some("no-cache"),
                "{path}"
            );
        }
    }

    #[tokio::test]
    async fn a_missing_file_is_a_404_not_the_index_page() {
        let client = client(WebConfig::default());
        for path in ["/assets/gone-9f8e.js", "/robots.txt", "/assets/"] {
            let (status, _, _) = get(&client, "GET", path).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
        }
    }

    #[tokio::test]
    async fn api_and_websocket_paths_are_never_the_client() {
        let client = client(WebConfig::default());
        for path in ["/api", "/api/unknown", "/ws"] {
            let (status, headers, body) = get(&client, "GET", path).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
            assert_eq!(
                header(&headers, "content-type"),
                Some("application/problem+json"),
                "{path}"
            );
            assert!(!body.contains("<title>"), "{path}");
        }
    }

    #[tokio::test]
    async fn only_reads_are_served() {
        let client = client(WebConfig::default());
        let (status, _, _) = get(&client, "POST", "/settings").await;
        assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
        let (status, _, body) = get(&client, "HEAD", "/").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.is_empty());
    }

    #[tokio::test]
    async fn no_path_leads_out_of_the_root() {
        let client = client(WebConfig::default());
        let root = client._dir.path();
        let name = format!(
            "{}-secret.txt",
            root.file_name().expect("name").to_string_lossy()
        );
        let outside = root.parent().expect("parent").join(&name);
        std::fs::write(&outside, "secret").expect("secret");
        std::os::unix::fs::symlink(&outside, root.join("link.txt")).expect("link");

        for path in [
            format!("/../{name}"),
            format!("/assets/../../{name}"),
            format!("/%2e%2e/{name}"),
            "/link.txt".to_string(),
        ] {
            let (_, _, body) = get(&client, "GET", &path).await;
            assert!(
                !body.contains("secret"),
                "{path} reached a file outside the root"
            );
        }
        std::fs::remove_file(outside).expect("cleanup");
    }

    #[tokio::test]
    async fn env_js_carries_the_settings_json_encoded() {
        let client = client(WebConfig {
            oidc_authority: Some("https://idp.example/realms/burst".into()),
            oidc_client_id: Some(r#"burst"</script><script>alert(1)//"#.into()),
            ..WebConfig::default()
        });
        let (status, headers, body) = get(&client, "GET", "/env.js").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            header(&headers, "content-type"),
            Some("text/javascript; charset=utf-8")
        );
        assert_eq!(header(&headers, "cache-control"), Some("no-cache"));

        let json = body
            .strip_prefix("window.__BURST_ENV__ = ")
            .and_then(|b| b.strip_suffix(";\n"))
            .expect("one assignment");
        let settings: serde_json::Value = serde_json::from_str(json).expect("valid JSON");
        assert_eq!(
            settings["OIDC_AUTHORITY"],
            "https://idp.example/realms/burst"
        );
        assert_eq!(
            settings["OIDC_CLIENT_ID"],
            r#"burst"</script><script>alert(1)//"#
        );
        assert_eq!(settings["OIDC_SCOPE"], "");
        assert_eq!(settings["LOCAL_ACCOUNTS"], "true");
    }

    #[test]
    fn env_js_tells_the_client_whether_burst_accounts_sign_in() {
        let settings = |enabled, open_registration| {
            let accounts = LocalAccountsConfig {
                enabled,
                open_registration,
                ..LocalAccountsConfig::default()
            };
            let js = render_env_js(&WebConfig::default(), &accounts);
            let json = js
                .strip_prefix("window.__BURST_ENV__ = ")
                .and_then(|b| b.strip_suffix(";\n"))
                .expect("one assignment")
                .to_string();
            serde_json::from_str::<serde_json::Value>(&json).expect("valid JSON")
        };
        assert_eq!(settings(true, false)["LOCAL_ACCOUNTS"], "true");
        assert_eq!(settings(true, false)["OPEN_REGISTRATION"], "false");
        assert_eq!(settings(true, true)["OPEN_REGISTRATION"], "true");
        assert_eq!(settings(false, true)["LOCAL_ACCOUNTS"], "false");
        assert_eq!(
            settings(false, true)["OPEN_REGISTRATION"],
            "false",
            "no registration without Burst accounts"
        );
        assert!(settings(true, false).get("LOGIN_LOCAL").is_none());
    }

    /// The only guard for the compiled-in client, and the first for a directory.
    #[test]
    fn only_paths_below_the_root_are_looked_up() {
        assert!(is_contained("index.html"));
        assert!(is_contained("assets/app-1a2b.js"));
        assert!(!is_contained(""));
        assert!(!is_contained("../secret.txt"));
        assert!(!is_contained("assets/../../secret.txt"));
        assert!(!is_contained("/etc/passwd"));
        assert!(!is_contained("./index.html"));
        assert!(!is_contained("assets\\..\\secret.txt"));
    }

    #[test]
    fn a_root_without_an_index_page_is_refused_at_startup() {
        let dir = tempfile::tempdir().expect("dir");
        let config = WebConfig {
            root: Some(dir.path().to_string_lossy().into_owned()),
            ..WebConfig::default()
        };
        let err = Web::from_config(&config, &LocalAccountsConfig::default())
            .err()
            .expect("no index.html");
        assert!(err.contains("index.html"), "{err}");
        assert!(
            Web::from_config(
                &WebConfig {
                    root: Some("/nonexistent/burst/web".into()),
                    ..WebConfig::default()
                },
                &LocalAccountsConfig::default()
            )
            .is_err()
        );
    }
}
