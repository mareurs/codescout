use anyhow::Result;
use axum::http::HeaderValue;
use axum::{
    http::header,
    response::Html,
    routing::{delete, get, post},
    Json, Router,
};
use std::path::{Path, PathBuf};
use tower_http::cors::CorsLayer;

use super::api;

/// Shared state passed to all handlers via axum State extractor.
#[derive(Clone)]
pub struct DashboardState {
    pub project_root: PathBuf,
}

pub fn build_router(project_root: &Path, port: u16) -> Result<Router> {
    let state = DashboardState {
        project_root: project_root.to_path_buf(),
    };

    // Restrict CORS to the exact port the dashboard is bound to. Allowing any
    // localhost port would let any local web app call memory write/delete endpoints.
    let localhost = format!("http://localhost:{port}");
    let loopback = format!("http://127.0.0.1:{port}");
    let allowed: Vec<HeaderValue> = [localhost, loopback]
        .into_iter()
        .filter_map(|s| s.parse().ok())
        .collect();

    let router = Router::new()
        .route("/", get(serve_index))
        .route("/dashboard.css", get(serve_css))
        .route("/dashboard.js", get(serve_js))
        .route("/api/health", get(health))
        .route("/api/project", get(api::project::get_project_info))
        .route("/api/config", get(api::config::get_config))
        .route("/api/index", get(api::index::get_index))
        .route("/api/drift", get(api::index::get_drift))
        .route("/api/usage", get(api::usage::get_usage))
        .route("/api/lsp", get(api::lsp::get_lsp))
        .route("/api/errors", get(api::errors::get_errors))
        .route("/api/memories", get(api::memories::list_memories))
        .route("/api/memories/{topic}", get(api::memories::get_memory))
        .route("/api/memories/{topic}", post(api::memories::write_memory))
        .route(
            "/api/memories/{topic}",
            delete(api::memories::delete_memory),
        )
        .route("/api/libraries", get(api::libraries::get_libraries))
        .layer(
            CorsLayer::new()
                .allow_origin(allowed)
                .allow_methods([
                    axum::http::Method::GET,
                    axum::http::Method::POST,
                    axum::http::Method::DELETE,
                ])
                .allow_headers([header::CONTENT_TYPE]),
        )
        // Memory write bodies are bounded at 1 MiB; anything bigger is a bug
        // or abuse. Applied globally since no endpoint legitimately exceeds it.
        .layer(tower_http::limit::RequestBodyLimitLayer::new(1024 * 1024))
        // 30s per-request timeout guards against slow-loris and runaway queries.
        .layer(tower_http::timeout::TimeoutLayer::with_status_code(
            axum::http::StatusCode::REQUEST_TIMEOUT,
            std::time::Duration::from_secs(30),
        ))
        .with_state(state);

    Ok(router)
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({"status": "ok"}))
}

#[cfg(not(debug_assertions))]
mod embedded {
    pub const INDEX_HTML: &str = include_str!("static/index.html");
    pub const DASHBOARD_CSS: &str = include_str!("static/dashboard.css");
    pub const DASHBOARD_JS: &str = include_str!("static/dashboard.js");
}

async fn serve_index() -> Html<String> {
    #[cfg(not(debug_assertions))]
    {
        Html(embedded::INDEX_HTML.to_string())
    }
    #[cfg(debug_assertions)]
    {
        // Anchor to CARGO_MANIFEST_DIR so dev reloads work regardless of CWD.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/dashboard/static/index.html");
        let content =
            std::fs::read_to_string(path).unwrap_or_else(|_| "Dashboard HTML not found".into());
        Html(content)
    }
}

async fn serve_css() -> ([(header::HeaderName, &'static str); 1], String) {
    #[cfg(not(debug_assertions))]
    let content = embedded::DASHBOARD_CSS.to_string();
    #[cfg(debug_assertions)]
    let content = {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/dashboard/static/dashboard.css");
        std::fs::read_to_string(path).unwrap_or_default()
    };
    ([(header::CONTENT_TYPE, "text/css")], content)
}

async fn serve_js() -> ([(header::HeaderName, &'static str); 1], String) {
    #[cfg(not(debug_assertions))]
    let content = embedded::DASHBOARD_JS.to_string();
    #[cfg(debug_assertions)]
    let content = {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/dashboard/static/dashboard.js");
        std::fs::read_to_string(path).unwrap_or_default()
    };
    ([(header::CONTENT_TYPE, "application/javascript")], content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use tower::util::ServiceExt;

    fn test_router(root: &std::path::Path) -> Router {
        build_router(root, 3000).unwrap()
    }

    #[tokio::test]
    async fn health_returns_ok() {
        let dir = tempfile::TempDir::new().unwrap();
        let app = test_router(dir.path());
        let req = Request::builder()
            .uri("/api/health")
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), 200);
    }

    #[tokio::test]
    async fn project_info_returns_root() {
        let dir = tempfile::TempDir::new().unwrap();
        let app = test_router(dir.path());
        let req = Request::builder()
            .uri("/api/project")
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), 200);
        let body = axum::body::to_bytes(resp.into_body(), 1_000_000)
            .await
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert!(json["root"].as_str().is_some());
    }

    #[tokio::test]
    async fn config_returns_json() {
        let dir = tempfile::TempDir::new().unwrap();
        let ce_dir = dir.path().join(".codescout");
        std::fs::create_dir_all(&ce_dir).unwrap();
        std::fs::write(
            ce_dir.join("project.toml"),
            "[project]\nname = \"test-project\"\n",
        )
        .unwrap();
        let app = test_router(dir.path());
        let req = Request::builder()
            .uri("/api/config")
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), 200);
        let body = axum::body::to_bytes(resp.into_body(), 1_000_000)
            .await
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["project"]["name"], "test-project");
    }

    #[tokio::test]
    async fn index_returns_not_available_without_db() {
        let dir = tempfile::TempDir::new().unwrap();
        let app = test_router(dir.path());
        let req = Request::builder()
            .uri("/api/index")
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), 200);
        let body = axum::body::to_bytes(resp.into_body(), 1_000_000)
            .await
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["available"], false);
    }

    #[tokio::test]
    async fn usage_returns_not_available_without_db() {
        let dir = tempfile::TempDir::new().unwrap();
        let app = test_router(dir.path());
        let req = Request::builder()
            .uri("/api/usage")
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), 200);
        let body = axum::body::to_bytes(resp.into_body(), 1_000_000)
            .await
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["available"], false);
    }

    #[tokio::test]
    async fn errors_returns_not_available_without_db() {
        let dir = tempfile::TempDir::new().unwrap();
        let app = test_router(dir.path());
        let req = Request::builder()
            .uri("/api/errors")
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), 200);
        let body = axum::body::to_bytes(resp.into_body(), 1_000_000)
            .await
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["available"], false);
    }

    #[tokio::test]
    async fn lsp_returns_not_available_without_db() {
        let dir = tempfile::TempDir::new().unwrap();
        let app = test_router(dir.path());
        let req = Request::builder()
            .uri("/api/lsp")
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), 200);
        let body = axum::body::to_bytes(resp.into_body(), 1_000_000)
            .await
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["available"], false);
    }

    #[tokio::test]
    async fn lsp_response_exposes_failures_and_recent_failures() {
        let dir = tempfile::TempDir::new().unwrap();
        // One successful start + one failed start for the same language.
        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        crate::usage::db::write_lsp_event(&conn, "kotlin", "new_session", 3000).unwrap();
        crate::usage::db::write_lsp_failure(
            &conn,
            "kotlin",
            "new_session",
            800,
            "LSP server disconnected",
        )
        .unwrap();
        drop(conn);

        let app = test_router(dir.path());
        let req = Request::builder()
            .uri("/api/lsp")
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), 200);
        let body = axum::body::to_bytes(resp.into_body(), 1_000_000)
            .await
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();

        // Field names here are the contract the dashboard JS reads.
        assert_eq!(json["available"], true);
        let kotlin = json["by_language"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["language"] == "kotlin")
            .expect("kotlin row present");
        assert_eq!(kotlin["starts"], 1);
        assert_eq!(kotlin["failures"], 1);
        let failures = json["recent_failures"].as_array().unwrap();
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0]["language"], "kotlin");
        assert_eq!(failures[0]["error"], "LSP server disconnected");
    }
    /// GET `uri` and return the JSON body.
    async fn get_json(dir: &std::path::Path, uri: &str) -> serde_json::Value {
        let req = Request::builder().uri(uri).body(Body::empty()).unwrap();
        let resp = test_router(dir).oneshot(req).await.unwrap();
        assert_eq!(resp.status(), 200);
        let body = axum::body::to_bytes(resp.into_body(), 1_000_000)
            .await
            .unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    #[tokio::test]
    async fn usage_response_names_the_recorder_scope_beside_the_counts() {
        let dir = tempfile::TempDir::new().unwrap();
        // The DB exists but holds no tool_calls: a zero the reader must not take
        // for "no native tool was used".
        drop(crate::usage::db::open_db(dir.path()).unwrap());

        let usage = get_json(dir.path(), "/api/usage").await;
        assert_eq!(usage["available"], true);
        assert_eq!(usage["scope"], crate::usage::RECORDER_SCOPE);
        assert!(usage["scope"]
            .as_str()
            .unwrap()
            .starts_with("codescout MCP calls only"));

        // Negative control: /api/lsp reads lsp_events, not tool_calls, so the
        // recorder-scope claim does not apply to it and must not be attached.
        let lsp = get_json(dir.path(), "/api/lsp").await;
        assert_eq!(lsp["available"], true);
        assert!(lsp.get("scope").is_none(), "lsp response: {lsp}");
    }
    /// The header total the dashboard prints beside `scope` ("MCP calls only") is `total_calls`.
    /// A `codescout call` row in it would make the label false for the figure beside it, so the
    /// door's rows come back in `door_calls` and `door`, and the JS prints them on a line of their
    /// own.
    #[tokio::test]
    async fn usage_total_counts_mcp_calls_only_and_the_door_comes_apart() {
        let dir = tempfile::TempDir::new().unwrap();
        let conn = crate::usage::db::open_db(dir.path()).unwrap();
        for tool in ["symbols", "symbols", "call:doc"] {
            conn.execute(
                "INSERT INTO tool_calls (tool_name, called_at, latency_ms, outcome, overflowed)
                 VALUES (?1, datetime('now'), 10, 'success', 0)",
                [tool],
            )
            .unwrap();
        }
        drop(conn);

        let usage = get_json(dir.path(), "/api/usage").await;
        assert_eq!(usage["available"], true);
        assert_eq!(usage["total_calls"], 2, "usage response: {usage}");
        let tools: Vec<&str> = usage["by_tool"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["tool"].as_str().unwrap())
            .collect();
        assert_eq!(tools, vec!["symbols"]);
        assert_eq!(usage["door_calls"], 1);
        assert_eq!(usage["door"][0]["tool"], "call:doc");
        assert_eq!(usage["door"][0]["calls"], 1);
    }

    #[tokio::test]
    async fn unavailable_usage_response_carries_no_scope() {
        // No DB -> no counts -> nothing for a scope to qualify.
        let dir = tempfile::TempDir::new().unwrap();
        let usage = get_json(dir.path(), "/api/usage").await;
        assert_eq!(usage["available"], false);
        assert!(usage.get("scope").is_none(), "usage response: {usage}");
    }

    #[tokio::test]
    async fn memories_list_returns_empty_for_fresh_project() {
        let dir = tempfile::TempDir::new().unwrap();
        let app = test_router(dir.path());
        let req = Request::builder()
            .uri("/api/memories")
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), 200);
        let body = axum::body::to_bytes(resp.into_body(), 1_000_000)
            .await
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert!(json["topics"].as_array().unwrap().is_empty());
    }

    #[tokio::test]
    async fn libraries_returns_empty_for_fresh_project() {
        let dir = tempfile::TempDir::new().unwrap();
        let app = test_router(dir.path());
        let req = Request::builder()
            .uri("/api/libraries")
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), 200);
        let body = axum::body::to_bytes(resp.into_body(), 1_000_000)
            .await
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert!(json["libraries"].as_array().unwrap().is_empty());
    }

    #[tokio::test]
    async fn cors_allows_localhost_origin() {
        let root = tempfile::TempDir::new().unwrap();
        let app = test_router(root.path());
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/health")
                    .header("Origin", "http://localhost:3000")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert!(response
            .headers()
            .contains_key("access-control-allow-origin"));
    }

    #[tokio::test]
    async fn cors_rejects_external_origin() {
        let root = tempfile::TempDir::new().unwrap();
        let app = test_router(root.path());
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/health")
                    .header("Origin", "https://evil.com")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert!(!response
            .headers()
            .contains_key("access-control-allow-origin"));
    }

    #[tokio::test]
    async fn cors_rejects_wrong_port() {
        let root = tempfile::TempDir::new().unwrap();
        // Router bound to port 3000 — a request from port 9999 must be rejected.
        let app = test_router(root.path());
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/health")
                    .header("Origin", "http://localhost:9999")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert!(
            !response
                .headers()
                .contains_key("access-control-allow-origin"),
            "wrong-port localhost must be rejected"
        );
    }
}
