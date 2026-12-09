use super::*;
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use tower::ServiceExt;
const TOKEN: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const OTHER: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
fn configured() -> Access {
    Access::parse(&serde_json::to_vec(&json!({"allowedHosts":["127.0.0.1:38112","localhost:38112"],"clients":[{"id":"a","sha256":crate::domain::sha256(TOKEN.as_bytes())},{"id":"b","sha256":crate::domain::sha256(OTHER.as_bytes())}]})).unwrap()).unwrap()
}
fn request(path: &str, token: Option<&str>) -> axum::http::request::Builder {
    let mut r = Request::builder()
        .uri(path)
        .header("Host", "127.0.0.1:38112");
    if let Some(token) = token {
        r = r.header("Authorization", format!("Bearer {token}"));
    }
    r
}
#[tokio::test]
async fn auth_origin_host_and_no_ui_boundary() {
    let app = app(configured(), None);
    for path in ["/v1/openapi.json", "/v1/discovery", "/mcp"] {
        let response = app
            .clone()
            .oneshot(request(path, None).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{path}");
    }
    let response = app
        .clone()
        .oneshot(
            request("/v1/openapi.json", Some(TOKEN))
                .header("Origin", "https://evil.example")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/v1/openapi.json")
                .header("Host", "evil.example")
                .header("Authorization", format!("Bearer {TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let response = app
        .clone()
        .oneshot(
            request("/v1/openapi.json", Some(TOKEN))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let doc: Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 2 * 1024 * 1024)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(doc["security"][0]["agentBearer"], json!([]));
    for path in ["/", "/stories", "/assets/workbench.js"] {
        let response = app
            .clone()
            .oneshot(request(path, Some(TOKEN)).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}
#[tokio::test]
async fn action_limit_shared_and_client_isolation() {
    let app = app(configured(), None);
    for _ in 0..6 {
        let response = app
            .clone()
            .oneshot(
                request("/v1/discovery?network=eth", Some(TOKEN))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }
    let response = app
        .clone()
        .oneshot(
            request("/v1/stories/window?mint=bad", Some(TOKEN))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(response.headers()["retry-after"], "60");
    let response = app
        .clone()
        .oneshot(
            request("/v1/discovery?network=eth", Some(OTHER))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}
#[tokio::test]
async fn client_capacity_releases_and_http_metadata_has_own_bound() {
    let access = configured();
    let headers = request("/", Some(TOKEN))
        .body(Body::empty())
        .unwrap()
        .headers()
        .clone();
    let c = access.authenticate(&headers).unwrap();
    let a = c.action().await.unwrap();
    let b = c.action().await.unwrap();
    assert!(c.action().await.is_err());
    drop(a);
    assert!(c.action().await.is_ok());
    drop(b);
    let app = app(configured(), None);
    for _ in 0..60 {
        assert_eq!(
            app.clone()
                .oneshot(
                    request("/v1/openapi.json", Some(TOKEN))
                        .body(Body::empty())
                        .unwrap()
                )
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
    }
    assert_eq!(
        app.oneshot(
            request("/v1/openapi.json", Some(TOKEN))
                .body(Body::empty())
                .unwrap()
        )
        .await
        .unwrap()
        .status(),
        StatusCode::TOO_MANY_REQUESTS
    );
}
#[tokio::test]
async fn mcp_initialization_and_catalog_are_authenticated_real_protocol() {
    let app = app(configured(), None);
    let response=app.oneshot(request("/mcp",Some(TOKEN)).method("POST").header("Content-Type","application/json").header("Accept","application/json, text/event-stream").body(Body::from(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"unit","version":"1"}}}).to_string())).unwrap()).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let value: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 65536).await.unwrap()).unwrap();
    assert_eq!(value["result"]["protocolVersion"], "2025-11-25");
    assert_eq!(value["result"]["serverInfo"]["name"], "MemeTrail");
}
async fn rpc(app: &Router, token: &str, method: &str, params: Value) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            request("/mcp", Some(token))
                .method("POST")
                .header("Content-Type", "application/json")
                .header("Accept", "application/json, text/event-stream")
                .header("MCP-Protocol-Version", "2025-11-25")
                .body(Body::from(
                    json!({"jsonrpc":"2.0","id":7,"method":method,"params":params}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 2 * 1024 * 1024)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}
#[tokio::test]
async fn mcp_catalog_calls_share_rest_action_budget_and_preserve_source_errors() {
    let app = app(configured(), None);
    let (status, catalog) = rpc(&app, TOKEN, "tools/list", json!({})).await;
    assert_eq!(status, StatusCode::OK);
    let tools = catalog["result"]["tools"].as_array().unwrap();
    let names: std::collections::HashSet<_> =
        tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        std::collections::HashSet::from([
            "discover_token",
            "investigate_token",
            "compare_pools",
            "verify_event"
        ])
    );
    for t in tools {
        assert_eq!(t["annotations"]["readOnlyHint"], true);
        assert_eq!(t["inputSchema"]["additionalProperties"], false);
        assert_eq!(
            t["inputSchema"]["properties"]["network"]["enum"],
            json!(["solana"])
        );
    }
    for _ in 0..3 {
        assert_eq!(
            app.clone()
                .oneshot(
                    request("/v1/discovery?network=eth", Some(TOKEN))
                        .body(Body::empty())
                        .unwrap()
                )
                .await
                .unwrap()
                .status(),
            StatusCode::BAD_REQUEST
        );
    }
    let args = json!({"name":"investigate_token","arguments":{"mint":crate::domain::WSOL}});
    for _ in 0..3 {
        let (status, value) = rpc(&app, TOKEN, "tools/call", args.clone()).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(value["result"]["isError"], true);
        assert_eq!(
            value["result"]["structuredContent"]["error"]["code"],
            "HISTORY_SOURCE_UNAVAILABLE"
        );
    }
    let (_, value) = rpc(&app, TOKEN, "tools/call", args.clone()).await;
    assert_eq!(
        value["result"]["structuredContent"]["error"]["code"],
        "AGENT_RATE_LIMITED"
    );
    let (_, value) = rpc(&app, OTHER, "tools/call", args).await;
    assert_eq!(
        value["result"]["structuredContent"]["error"]["code"],
        "HISTORY_SOURCE_UNAVAILABLE"
    );
}
#[tokio::test]
async fn mcp_rejects_unknown_tools_network_url_fields_and_oversize_body() {
    let app = app(configured(), None);
    let (_, unknown) = rpc(
        &app,
        TOKEN,
        "tools/call",
        json!({"name":"send_transaction","arguments":{}}),
    )
    .await;
    assert_eq!(unknown["error"]["code"], -32602);
    for (args, code) in [
        (
            json!({"name":"discover_token","arguments":{"network":"eth"}}),
            "UNSUPPORTED_NETWORK",
        ),
        (
            json!({"name":"investigate_token","arguments":{"mint":crate::domain::WSOL,"rpcUrl":"https://evil.example"}}),
            "INVALID_INPUT",
        ),
    ] {
        let (_, value) = rpc(&app, TOKEN, "tools/call", args).await;
        assert_eq!(value["result"]["isError"], true);
        assert_eq!(value["result"]["structuredContent"]["error"]["code"], code);
        assert!(
            serde_json::from_value::<super::mcp::Envelope>(
                value["result"]["structuredContent"].clone()
            )
            .is_ok()
        );
    }
    let response = app
        .clone()
        .oneshot(
            request("/mcp", Some(TOKEN))
                .method("POST")
                .header("Content-Type", "application/json")
                .header("Accept", "application/json, text/event-stream")
                .body(Body::from("x".repeat(65537)))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let response = app
        .oneshot(
            request("/mcp", None)
                .method("POST")
                .header("Origin", "https://evil.example")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}
#[tokio::test]
async fn duplicate_credentials_and_revoked_keys_fail_closed() {
    let mut doc = json!({"allowedHosts":["127.0.0.1:38112"],"clients":[{"id":"a","sha256":crate::domain::sha256(TOKEN.as_bytes())},{"id":"b","sha256":crate::domain::sha256(TOKEN.as_bytes())}]});
    assert!(Access::parse(&serde_json::to_vec(&doc).unwrap()).is_err());
    doc["clients"] = json!([{"id":"b","sha256":crate::domain::sha256(OTHER.as_bytes())}]);
    let access = Access::parse(&serde_json::to_vec(&doc).unwrap()).unwrap();
    let response = app(access, None)
        .oneshot(request("/mcp", Some(TOKEN)).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let body = to_bytes(response.into_body(), 65536).await.unwrap();
    assert!(!String::from_utf8_lossy(&body).contains(TOKEN));
}
#[tokio::test]
async fn advertised_output_schema_accepts_success_and_domain_error_envelopes() {
    let app = app(configured(), None);
    let (_, catalog) = rpc(&app, TOKEN, "tools/list", json!({})).await;
    for t in catalog["result"]["tools"].as_array().unwrap() {
        let variants = t["outputSchema"]["anyOf"].as_array().unwrap_or_else(|| {
            panic!(
                "Schema must admit source and rate-limit error results: {}",
                t["outputSchema"]
            )
        });
        let required: Vec<_> = variants
            .iter()
            .map(|v| v["required"].as_array().unwrap())
            .collect();
        assert!(
            required
                .iter()
                .any(|r| r.contains(&json!("data")) && r.contains(&json!("meta")))
        );
        assert!(required.iter().any(|r| r.contains(&json!("error"))));
    }
}
#[tokio::test]
async fn configured_private_host_reaches_sdk_instead_of_sdk_default_loopback_rejection() {
    let access=Access::parse(&serde_json::to_vec(&json!({"allowedHosts":["internal-agent:3002"],"clients":[{"id":"a","sha256":crate::domain::sha256(TOKEN.as_bytes())}]})).unwrap()).unwrap();
    let response=app(access,None).oneshot(Request::builder().uri("/mcp").method("POST").header("Host","internal-agent:3002").header("Authorization",format!("Bearer {TOKEN}")).header("Content-Type","application/json").header("Accept","application/json, text/event-stream").body(Body::from(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"unit","version":"1"}}}).to_string())).unwrap()).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}
#[tokio::test]
async fn mcp_closed_hour_arguments_document_the_accepted_wire_format() {
    let app = app(configured(), None);
    let (_, catalog) = rpc(&app, TOKEN, "tools/list", json!({})).await;
    for t in catalog["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["name"] != "discover_token")
    {
        let field = &t["inputSchema"]["properties"]["endUtc"];
        assert!(
            field["description"]
                .as_str()
                .is_some_and(|d| d.contains("YYYY-MM-DDTHH:MM") && d.contains("UTC")),
            "Agent must not have to infer the timestamp format"
        );
        assert!(
            field["examples"]
                .as_array()
                .is_some_and(|v| v.iter().any(|e| e
                    .as_str()
                    .is_some_and(|s| s.len() == 16 && s.ends_with(":00"))))
        );
    }
}
