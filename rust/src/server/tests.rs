use super::*;
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use tower::ServiceExt;
#[tokio::test]
async fn only_memetrail_routes_exist_and_old_features_are_gone() {
    let app = app(None, None);
    for path in [
        "/",
        "/stories",
        "/assets/base.css",
        "/assets/stories.js",
        "/assets/memetrail-mark.svg",
    ] {
        let r = app
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::OK, "{path}");
        assert!(
            r.headers()["content-security-policy"]
                .to_str()
                .unwrap()
                .contains("script-src 'self'")
        );
    }
    for path in [
        "/graph",
        "/wallet",
        "/simulator",
        "/monitor",
        "/account",
        "/account/sign-in",
        "/v1/snapshots/latest",
        "/v1/replay/window",
    ] {
        assert_eq!(
            app.clone()
                .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
                .await
                .unwrap()
                .status(),
            StatusCode::NOT_FOUND,
            "{path}"
        );
    }
}
#[tokio::test]
async fn bad_inputs_stay_errors_without_fixtures_or_other_networks() {
    let app = app(None, None);
    for (path, status) in [
        ("/v1/stories/window", 400),
        ("/v1/stories/window?mint=fixture:A", 400),
        (
            "/v1/stories/window?mint=So11111111111111111111111111111111111111112&network=eth",
            400,
        ),
        (
            "/v1/stories/window?mint=So11111111111111111111111111111111111111112&rpcUrl=https://example.com",
            400,
        ),
        (
            "/v1/stories/window?mint=So11111111111111111111111111111111111111112",
            503,
        ),
        ("/stories?mint=fixture:A", 400),
    ] {
        let r = app
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(r.status().as_u16(), status, "{path}");
    }
    let r = app
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let html = String::from_utf8(
        to_bytes(r.into_body(), 2 * 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(html.contains("MemeTrail") && html.contains(r#"href="/history""#));
    assert!(!html.contains("Contagion") && !html.contains("href=\"/account"));
}
#[tokio::test]
async fn get_and_head_root_and_api_share_lookup_limit() {
    let app = app(None, None);
    for i in 0..7 {
        let (method, path) = if i % 2 == 0 {
            ("GET", "/?mint=So11111111111111111111111111111111111111112")
        } else {
            (
                "HEAD",
                "/v1/stories/window?mint=So11111111111111111111111111111111111111112",
            )
        };
        let mut req = Request::builder()
            .method(method)
            .uri(path)
            .body(Body::empty())
            .unwrap();
        req.extensions_mut()
            .insert(ConnectInfo("127.0.0.1:1234".parse::<SocketAddr>().unwrap()));
        let r = app.clone().oneshot(req).await.unwrap();
        assert_eq!(
            r.status(),
            if i == 6 {
                StatusCode::TOO_MANY_REQUESTS
            } else {
                StatusCode::SERVICE_UNAVAILABLE
            }
        );
        if i == 6 {
            assert_eq!(r.headers()[header::RETRY_AFTER], "60");
        }
    }
}
#[test]
fn untrusted_forwarded_header_cannot_change_rate_identity() {
    let mut req = Request::builder()
        .uri("/")
        .header("x-forwarded-for", "192.0.2.1")
        .body(Body::empty())
        .unwrap();
    req.extensions_mut()
        .insert(ConnectInfo("127.0.0.1:1234".parse::<SocketAddr>().unwrap()));
    assert_eq!(client_ip(&req, None), Some("127.0.0.1".parse().unwrap()));
    assert_eq!(
        client_ip(&req, Some("127.0.0.1".parse().unwrap())),
        Some("192.0.2.1".parse().unwrap())
    );
}

#[tokio::test]
async fn regression_limited_html_keeps_the_users_lookup() {
    let app = app(None, None);
    let mint = crate::domain::WSOL;
    for _ in 0..6 {
        let mut req = Request::builder()
            .uri(format!("/stories?mint={mint}&network=eth"))
            .body(Body::empty())
            .unwrap();
        req.extensions_mut().insert(ConnectInfo(
            "192.0.2.44:1234".parse::<SocketAddr>().unwrap(),
        ));
        assert_eq!(
            app.clone().oneshot(req).await.unwrap().status(),
            StatusCode::BAD_REQUEST
        );
    }
    let mut req = Request::builder()
        .uri(format!(
            "/stories?mint={mint}&endUtc=2026-12-08T01%3A00&hours=6&network=solana"
        ))
        .body(Body::empty())
        .unwrap();
    req.extensions_mut().insert(ConnectInfo(
        "192.0.2.44:1234".parse::<SocketAddr>().unwrap(),
    ));
    let response = app.oneshot(req).await.unwrap();
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    let text = String::from_utf8(
        to_bytes(response.into_body(), 2 * 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(
        text.contains(&format!("value=\"{mint}\"")),
        "rate limiting must keep the mint"
    );
    assert!(
        text.contains("value=\"2026-12-08T01:00\""),
        "rate limiting must keep the UTC window"
    );
    assert!(
        text.contains("value=\"6\" selected"),
        "rate limiting must keep the duration"
    );
}

#[tokio::test]
async fn regression_comparison_refuses_duplicate_or_missing_pools() {
    let app = app(None, None);
    let mint = crate::domain::WSOL;
    for path in [
        format!("/v1/stories/compare?mint={mint}&poolA={mint}&poolB={mint}&network=solana"),
        format!("/v1/stories/compare?mint={mint}&network=solana"),
        format!("/compare?mint={mint}&poolA={mint}&network=solana"),
    ] {
        let r = app
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn regression_event_verification_rejects_invalid_report_binding() {
    let app = app(None, None);
    let path = format!(
        "/v1/stories/verify?mint={}&pool={}&endUtc=2026-12-08T01%3A00&hours=24&network=solana&eventId=bad&reportHash=bad",
        crate::domain::WSOL,
        crate::domain::USDC_MINT
    );
    let r = app
        .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn regression_empty_pool_means_explicit_automatic_selection() {
    let path = format!(
        "/v1/stories/window?mint={}&pool=&endUtc=2026-12-08T01%3A00&hours=6&network=solana",
        crate::domain::WSOL
    );
    let r = app(None, None)
        .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(
        r.status(),
        StatusCode::SERVICE_UNAVAILABLE,
        "automatic pool choice must reach the source boundary, not reject an empty select value"
    );
}

#[tokio::test]
async fn regression_same_origin_evidence_fetch_is_allowed_by_csp() {
    let r = app(None, None)
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let csp = r.headers()["content-security-policy"].to_str().unwrap();
    assert!(
        csp.contains("connect-src 'self'"),
        "interactive evidence checks need same-origin fetch without granting external connections"
    );
    assert!(!csp.contains("connect-src *"));
}

#[tokio::test]
async fn discovery_shell_bootstraps_safe_query_and_local_assets_without_a_second_lookup() {
    let response = app(None, None)
        .oneshot(
            Request::builder()
                .uri("/discover?query=%3C%2Fscript%3E%3Csvg%3E&network=solana")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let text = String::from_utf8(
        to_bytes(response.into_body(), 2 * 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    let payload = text
        .split("<script id=\"memetrail-bootstrap\" type=\"application/json\">")
        .nth(1)
        .expect("real server bootstrap")
        .split("</script>")
        .next()
        .unwrap();
    assert!(!payload.contains("</script>"));
    let value: Value = serde_json::from_str(payload).unwrap();
    assert_eq!(value["discoveryQuery"]["query"], "</script><svg>");
    assert!(value["report"].is_null());
    assert!(value["error"].is_string());
    assert!(text.contains("<noscript>"));
    for path in ["/assets/workbench.css", "/assets/workbench.js"] {
        let r = app(None, None)
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::OK, "{path}");
    }
}

#[tokio::test]
async fn discovery_boundary_validates_before_provider_and_never_falls_back_to_examples() {
    for (uri, status) in [
        ("/v1/discovery?network=eth&query=bonk", 400),
        ("/v1/discovery?query=https%3A%2F%2Fexample.com", 400),
        ("/v1/discovery?query=a", 400),
        (
            "/v1/discovery?query=bonk&rpcUrl=https%3A%2F%2Fexample.com",
            400,
        ),
        ("/v1/discovery?query=bonk&network=solana", 503),
        ("/discover", 503),
    ] {
        let r = app(None, None)
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(r.status().as_u16(), status, "{uri}");
    }
}

#[tokio::test]
async fn focus_is_local_state_and_asset_keeps_existing_api_validation() {
    let a = app(None, None);
    let r = a
        .clone()
        .oneshot(
            Request::builder()
                .uri("/assets/focus.mjs")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert!(
        r.headers()["content-type"]
            .to_str()
            .unwrap()
            .contains("javascript")
    );
    let r=a.oneshot(Request::builder().uri("/v1/stories/window?mint=So11111111111111111111111111111111111111112&focus=1700000000").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(
        r.status(),
        StatusCode::BAD_REQUEST,
        "focus must not become an unsupported provider/API query field"
    );
}

#[test]
fn focused_hour_count_is_selected_in_server_rendered_fallback() {
    for hours in [3, 7, 13] {
        let q = StoryQuery {
            hours: Some(hours),
            ..Default::default()
        };
        let page = web::stories(&q, None, None).0;
        assert!(
            page.contains(&format!("<option value=\"{hours}\" selected>")),
            "{hours}h focus window must remain selected without JavaScript"
        );
    }
}

#[tokio::test]
async fn pinned_three_modules_keep_csp_negotiate_gzip_and_cache_without_caching_reports() {
    let app = app(None, None);
    for (encoding, compressed) in [
        ("gzip, deflate", true),
        ("identity", false),
        ("gzip;q=0", false),
    ] {
        let r = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/assets/vendor/three-r187/three.module.js")
                    .header(header::ACCEPT_ENCODING, encoding)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(
            r.headers()[header::CONTENT_TYPE],
            "text/javascript; charset=utf-8"
        );
        assert_eq!(
            r.headers()[header::CACHE_CONTROL],
            "public, max-age=31536000, immutable"
        );
        assert_eq!(r.headers()[header::VARY], "Accept-Encoding");
        assert!(
            r.headers()["content-security-policy"]
                .to_str()
                .unwrap()
                .contains("script-src 'self'")
        );
        assert_eq!(
            r.headers().contains_key(header::CONTENT_ENCODING),
            compressed
        );
        let bytes = to_bytes(r.into_body(), 3_000_000).await.unwrap();
        let expected: &[u8] = if compressed {
            include_bytes!("../assets/three.module.js.gz")
        } else {
            include_bytes!("../assets/three.module.js")
        };
        assert_eq!(bytes.as_ref(), expected);
    }
    let report = app
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(report.headers()[header::CACHE_CONTROL], "no-store");
}

async fn private_agent_api_json(router: Router, path: &str) -> (StatusCode, Value) {
    let response = router
        .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    assert_eq!(
        response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("application/json"),
        "{path} must keep the existing JSON contract"
    );
    let bytes = to_bytes(response.into_body(), 2 * 1024 * 1024)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test]
async fn private_agent_api_matches_public_validation_and_source_errors() {
    let mint = crate::domain::WSOL;
    let pool = crate::domain::USDC_MINT;
    let end = chrono::Utc::now().format("%Y-%m-%dT%H:00").to_string();
    let hash = "a".repeat(64);
    let cases = [
        (
            "/v1/discovery".to_owned(),
            StatusCode::SERVICE_UNAVAILABLE,
            "HISTORY_SOURCE_UNAVAILABLE",
        ),
        (
            format!("/v1/stories/window?mint={mint}&endUtc={end}&hours=1&network=solana"),
            StatusCode::SERVICE_UNAVAILABLE,
            "HISTORY_SOURCE_UNAVAILABLE",
        ),
        (
            format!(
                "/v1/stories/compare?mint={mint}&poolA={mint}&poolB={pool}&endUtc={end}&hours=1&network=solana"
            ),
            StatusCode::SERVICE_UNAVAILABLE,
            "HISTORY_SOURCE_UNAVAILABLE",
        ),
        (
            format!(
                "/v1/stories/verify?mint={mint}&pool={pool}&endUtc={end}&hours=1&network=solana&eventId={hash}&reportHash={hash}"
            ),
            StatusCode::SERVICE_UNAVAILABLE,
            "HISTORY_SOURCE_UNAVAILABLE",
        ),
        (
            "/v1/stories/window?mint=fixture:A".to_owned(),
            StatusCode::BAD_REQUEST,
            "INVALID_INPUT",
        ),
        (
            format!("/v1/stories/compare?mint={mint}&poolA={pool}&poolB={pool}"),
            StatusCode::BAD_REQUEST,
            "INVALID_INPUT",
        ),
        (
            format!("/v1/stories/verify?mint={mint}&pool={pool}&eventId=bad&reportHash=bad"),
            StatusCode::BAD_REQUEST,
            "INVALID_INPUT",
        ),
    ];
    for (path, expected_status, expected_code) in cases {
        let public = private_agent_api_json(app(None, None), &path).await;
        let private = private_agent_api_json(agent_api(None), &path).await;
        assert_eq!(public.0, expected_status, "{path}");
        assert_eq!(public.1["error"]["code"], expected_code, "{path}");
        assert_eq!(
            private, public,
            "private/public responses differ for {path}"
        );
    }
}

#[tokio::test]
async fn private_agent_api_rejects_other_networks_and_caller_supplied_urls() {
    let mint = crate::domain::WSOL;
    let pool = crate::domain::USDC_MINT;
    let hash = "a".repeat(64);
    let routes = [
        ("/v1/discovery", "query=BONK".to_owned()),
        ("/v1/stories/window", format!("mint={mint}")),
        (
            "/v1/stories/compare",
            format!("mint={mint}&poolA={mint}&poolB={pool}"),
        ),
        (
            "/v1/stories/verify",
            format!("mint={mint}&pool={pool}&eventId={hash}&reportHash={hash}"),
        ),
    ];
    for (route, query) in routes {
        for (suffix, code) in [
            ("network=eth", "UNSUPPORTED_NETWORK"),
            ("network=devnet", "UNSUPPORTED_NETWORK"),
            (
                "network=solana&rpcUrl=https%3A%2F%2Fexample.invalid",
                "INVALID_INPUT",
            ),
            (
                "network=solana&providerUrl=https%3A%2F%2Fexample.invalid",
                "INVALID_INPUT",
            ),
        ] {
            let path = format!("{route}?{query}&{suffix}");
            let public = private_agent_api_json(app(None, None), &path).await;
            let private = private_agent_api_json(agent_api(None), &path).await;
            assert_eq!(public.0, StatusCode::BAD_REQUEST, "{path}");
            assert_eq!(public.1["error"]["code"], code, "{path}");
            assert_eq!(private, public, "{path}");
        }
    }
}

#[tokio::test]
async fn private_agent_api_exposes_only_json_routes_and_the_shared_openapi_contract() {
    let public = private_agent_api_json(app(None, None), "/v1/openapi.json").await;
    let private = private_agent_api_json(agent_api(None), "/v1/openapi.json").await;
    assert_eq!(private, public);
    assert_eq!(private.0, StatusCode::OK);
    assert_eq!(private.1["paths"].as_object().unwrap().len(), 4);
    for path in [
        "/",
        "/stories",
        "/discover",
        "/compare",
        "/assets/base.css",
        "/healthz",
        "/v1/health",
    ] {
        let response = agent_api(None)
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
    }
    let response = agent_api(None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/discovery")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn private_agent_api_leaves_client_limits_to_the_authenticated_gateway() {
    let private = agent_api(None);
    for _ in 0..7 {
        let mut request = Request::builder()
            .uri("/v1/discovery?query=BONK&network=solana")
            .body(Body::empty())
            .unwrap();
        request.extensions_mut().insert(ConnectInfo(
            "192.0.2.81:1234".parse::<SocketAddr>().unwrap(),
        ));
        let response = private.clone().oneshot(request).await.unwrap();
        assert_eq!(
            response.status(),
            StatusCode::SERVICE_UNAVAILABLE,
            "the inner private router must not apply the public per-IP budget"
        );
    }
}

#[tokio::test]
async fn p1_regression_encoded_lookup_names_share_get_head_limit_on_all_routes() {
    for path in [
        "/",
        "/stories",
        "/v1/stories/window",
        "/compare",
        "/v1/stories/compare",
    ] {
        for method in ["GET", "HEAD"] {
            for key in ["mint", "%6dint", "m%69nt", "mi%6Et", "%6D%69%6e%74"] {
                let router = app(None, None);
                for attempt in 0..7 {
                    let mut req = Request::builder()
                        .method(method)
                        .uri(if path.contains("compare") {
                            format!(
                                "{path}?{key}={}&poolA={}&poolB={}&network=solana",
                                crate::domain::WSOL,
                                crate::domain::WSOL,
                                crate::domain::USDC_MINT
                            )
                        } else {
                            format!("{path}?{key}={}&network=solana", crate::domain::WSOL)
                        })
                        .body(Body::empty())
                        .unwrap();
                    req.extensions_mut()
                        .insert(ConnectInfo("127.0.0.1:1234".parse::<SocketAddr>().unwrap()));
                    let response = router.clone().oneshot(req).await.unwrap();
                    if attempt == 6 {
                        assert_eq!(
                            response.status(),
                            StatusCode::TOO_MANY_REQUESTS,
                            "{method} {path} key={key} must charge the same lookup bucket"
                        );
                        assert_eq!(response.headers()[header::RETRY_AFTER], "60");
                    } else {
                        assert_eq!(
                            response.status(),
                            StatusCode::SERVICE_UNAVAILABLE,
                            "valid lookup must reach reader before the limit"
                        );
                    }
                }
            }
        }
    }
}

#[tokio::test]
async fn p1_regression_plain_and_encoded_routes_share_one_lookup_bucket() {
    let router = app(None, None);
    for (i, (method, path, key)) in [
        ("GET", "/", "mint"),
        ("HEAD", "/stories", "%6dint"),
        ("GET", "/v1/stories/window", "m%69nt"),
        ("HEAD", "/", "mi%6Et"),
        ("GET", "/compare", "%6D%69%6e%74"),
        ("HEAD", "/v1/stories/compare", "mint"),
        ("GET", "/v1/stories/window", "%6dint"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut req = Request::builder()
            .method(method)
            .uri(format!(
                "{path}?{key}={}&network=solana",
                crate::domain::WSOL
            ))
            .body(Body::empty())
            .unwrap();
        req.extensions_mut()
            .insert(ConnectInfo("127.0.0.1:1234".parse::<SocketAddr>().unwrap()));
        let response = router.clone().oneshot(req).await.unwrap();
        assert_eq!(response.status() == StatusCode::TOO_MANY_REQUESTS, i == 6);
    }
}

#[tokio::test]
async fn p1_regression_malformed_or_duplicate_lookup_queries_cannot_skip_budget() {
    for query in ["mint=x&%6dint=y", "mint=%FF", "mint=%", "%6dint="] {
        let router = app(None, None);
        for attempt in 0..7 {
            let mut req = Request::builder()
                .uri(format!("/v1/stories/window?{query}"))
                .body(Body::empty())
                .unwrap();
            req.extensions_mut()
                .insert(ConnectInfo("127.0.0.1:1234".parse::<SocketAddr>().unwrap()));
            let response = router.clone().oneshot(req).await.unwrap();
            assert_eq!(
                response.status(),
                if attempt == 6 {
                    StatusCode::TOO_MANY_REQUESTS
                } else {
                    StatusCode::BAD_REQUEST
                },
                "query={query}"
            );
        }
    }
}

#[tokio::test]
async fn feature_pages_have_independent_routes_and_readable_docs() {
    let router = app(None, None);
    for (path, heading) in [
        ("/", "Trace the move."),
        ("/stories", "Investigate a token"),
        ("/compare", "Compare pools"),
        ("/history", "Your investigations"),
        ("/docs", "MemeTrail documentation"),
        ("/docs/getting-started", "Your first investigation"),
        ("/docs/methodology", "How events are detected"),
        ("/docs/data-quality", "Read the limits"),
        ("/docs/api", "API and MCP"),
    ] {
        let response = router
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        let body = to_bytes(response.into_body(), 2_000_000).await.unwrap();
        let text = std::str::from_utf8(&body).unwrap();
        assert!(
            text.contains(heading),
            "{path} missing readable page heading"
        );
        assert!(
            text.contains("href=\"/docs\""),
            "{path} missing Docs navigation"
        );
        if path.starts_with("/docs")
            || path == "/history"
            || path == "/stories"
            || path == "/compare"
        {
            assert!(
                !text.contains("id=\"signal-core\""),
                "{path} must not embed landing hero"
            );
        }
    }
    let response = router
        .oneshot(
            Request::builder()
                .uri("/docs/unknown")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn comparison_catalog_step_is_explicit_and_source_failure_stays_an_error() {
    let router = app(None, None);
    let response = router
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/compare?mint={}&network=solana",
                    crate::domain::WSOL
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    let body = to_bytes(response.into_body(), 2_000_000).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    assert!(html.contains("Find pools"));
    assert!(html.contains(crate::domain::WSOL));
}

#[tokio::test]
async fn tool_errors_keep_their_feature_page_and_lookup_input() {
    let router = app(None, None);
    for (path, title) in [
        ("/stories?mint=bad".to_owned(), "Investigate a token"),
        (
            format!(
                "/compare?mint={}&poolA={}&poolB={}",
                crate::domain::WSOL,
                crate::domain::WSOL,
                crate::domain::WSOL
            ),
            "Compare pools",
        ),
    ] {
        let response = router
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let body = to_bytes(response.into_body(), 2_000_000).await.unwrap();
        let html = std::str::from_utf8(&body).unwrap();
        assert!(html.contains(&format!("<h1>{title}</h1>")));
        assert!(html.contains(r#"role="alert""#));
        assert!(!html.contains(r#"id="signal-core""#));
    }
}

#[tokio::test]
async fn investigation_error_form_escapes_and_preserves_lookup_inputs() {
    let response = app(None, None)
        .oneshot(
            Request::builder()
                .uri("/stories?mint=%3C%2Fscript%3E%3Csvg%3E&endUtc=2026-12-08T01%3A00&hours=6")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = to_bytes(response.into_body(), 2_000_000).await.unwrap();
    let text = std::str::from_utf8(&body).unwrap();
    assert!(text.contains("&lt;/script&gt;&lt;svg&gt;"));
    assert!(text.contains("2026-12-08T01:00"));
    assert!(!text.contains("</script><svg>"));
}
