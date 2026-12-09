mod access;
mod mcp;
pub use access::Access;
use access::Client;
use axum::{
    Json, Router,
    body::to_bytes,
    extract::{DefaultBodyLimit, State},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};
use tower::ServiceExt;

pub fn app(access: Access, history: Option<crate::history::Client>) -> Router {
    let backend = crate::server::agent_api(history);
    let handler = mcp::Agent {
        backend: backend.clone(),
    };
    let service = rmcp::transport::streamable_http_server::StreamableHttpService::<
        _,
        rmcp::transport::streamable_http_server::session::local::LocalSessionManager,
    >::new(
        move || Ok(handler.clone()),
        Default::default(),
        rmcp::transport::streamable_http_server::StreamableHttpServerConfig::default()
            .with_allowed_hosts(access.hosts.iter().cloned())
            .with_legacy_session_mode(false)
            .with_json_response(true)
            .with_max_request_body_bytes(65536)
            .enforce_origin_validation(),
    );
    let doc_backend = backend.clone();
    Router::new()
        .route(
            "/v1/openapi.json",
            axum::routing::get(move || agent_document(doc_backend.clone())),
        )
        .route_service("/mcp", service)
        .fallback_service(backend)
        .layer(DefaultBodyLimit::max(65536))
        .layer(middleware::from_fn_with_state(access, guard))
        .route(
            "/v1/health",
            axum::routing::get(|| async {
                Json(json!({"status":"ok","product":"MemeTrail private agent gateway"}))
            }),
        )
}
fn error(status: StatusCode, code: &'static str, message: &'static str) -> Response {
    let mut r = (
        status,
        Json(json!({"error":{"code":code,"message":message}})),
    )
        .into_response();
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    if status == StatusCode::UNAUTHORIZED {
        r.headers_mut().insert(
            header::WWW_AUTHENTICATE,
            header::HeaderValue::from_static("Bearer realm=\"MemeTrail private integration\""),
        );
    }
    if status == StatusCode::TOO_MANY_REQUESTS {
        r.headers_mut()
            .insert(header::RETRY_AFTER, header::HeaderValue::from_static("60"));
    }
    r
}
async fn guard(
    State(access): State<Access>,
    mut request: axum::extract::Request,
    next: Next,
) -> Response {
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok());
    if request.headers().contains_key(header::ORIGIN)
        || !host.is_some_and(|h| access.hosts.contains(h))
    {
        return error(
            StatusCode::FORBIDDEN,
            "AGENT_ORIGIN_REJECTED",
            "Only configured private integration hosts without browser Origin are supported.",
        );
    }
    let Some(client) = access.authenticate(request.headers()) else {
        return error(
            StatusCode::UNAUTHORIZED,
            "AGENT_UNAUTHORIZED",
            "A configured private integration Bearer token is required.",
        );
    };
    let _ingress = match client.http().await {
        Ok(p) => p,
        Err(code) => {
            return error(
                StatusCode::TOO_MANY_REQUESTS,
                code,
                "Wait one minute or for an active request to finish.",
            );
        }
    };
    if request.uri().path() == "/mcp" && request.method() == axum::http::Method::POST {
        let (parts, body) = request.into_parts();
        let bytes =
            match tokio::time::timeout(std::time::Duration::from_secs(10), to_bytes(body, 65536))
                .await
            {
                Ok(Ok(bytes)) => bytes,
                Ok(Err(_)) => {
                    return error(
                        StatusCode::PAYLOAD_TOO_LARGE,
                        "AGENT_BODY_TOO_LARGE",
                        "MCP requests are limited to64KiB.",
                    );
                }
                Err(_) => {
                    return error(
                        StatusCode::REQUEST_TIMEOUT,
                        "AGENT_BODY_TIMEOUT",
                        "MCP request body must arrive within10seconds.",
                    );
                }
            };
        request = axum::http::Request::from_parts(parts, axum::body::Body::from(bytes));
    }
    if request.uri().query().is_some_and(|q| q.len() > 8192) {
        return error(
            StatusCode::BAD_REQUEST,
            "INVALID_INPUT",
            "Query is too large.",
        );
    }
    let path = request.uri().path();
    let _permit = if matches!(
        path,
        "/v1/discovery" | "/v1/stories/window" | "/v1/stories/compare" | "/v1/stories/verify"
    ) {
        match client.action().await {
            Ok(p) => Some(p),
            Err(code) => {
                return error(
                    StatusCode::TOO_MANY_REQUESTS,
                    code,
                    "Wait one minute or for an active request to finish.",
                );
            }
        }
    } else {
        None
    };
    // SDK copies these request parts into RequestContext; tools use this same client.
    request.extensions_mut().insert(client.clone());
    let mut result = next.run(request).await;
    result.headers_mut().insert(
        "x-memetrail-client",
        header::HeaderValue::from_str(&client.id).expect("validated client id"),
    );
    result.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    result.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        header::HeaderValue::from_static("nosniff"),
    );
    result
}
async fn agent_document(backend: Router) -> Response {
    let response = backend
        .oneshot(
            axum::http::Request::builder()
                .uri("/v1/openapi.json")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let Ok(bytes) = to_bytes(response.into_body(), 2 * 1024 * 1024).await else {
        return error(
            StatusCode::SERVICE_UNAVAILABLE,
            "DOCUMENT_UNAVAILABLE",
            "API document unavailable.",
        );
    };
    let Ok(mut doc) = serde_json::from_slice::<Value>(&bytes) else {
        return error(
            StatusCode::SERVICE_UNAVAILABLE,
            "DOCUMENT_UNAVAILABLE",
            "API document unavailable.",
        );
    };
    doc["info"]["title"] = json!("MemeTrail private agent investigation API");
    doc["servers"] = json!([{"url":"/","description":"Private loopback/SSH integration only"}]);
    doc["components"]["securitySchemes"]["agentBearer"] = json!({"type":"http","scheme":"bearer","description":"Private integration token; no website account or OAuth discovery"});
    doc["security"] = json!([{"agentBearer":[]}]);
    doc["x-memetrail-client-limits"] = json!({"httpRequestsPerMinute":60,"dataActionsPerMinute":6,"activeDataActions":2,"activeHttpRequests":8,"mcpBodyLimitBytes":65536,"mcpBodyReadTimeoutSeconds":10,"sharedAcross":"REST and MCP","persistence":"Per-client limits reset on gateway restart; provider quota/cooldowns persist in the shared database"});
    if let Some(paths) = doc["paths"].as_object_mut() {
        for item in paths.values_mut() {
            item["get"]["responses"]["401"] =
                json!({"description":"Private integration token missing or revoked"});
            item["get"]["responses"]["403"] =
                json!({"description":"Browser Origin or Host rejected"});
        }
    }
    Json(doc).into_response()
}
#[cfg(test)]
mod tests;
