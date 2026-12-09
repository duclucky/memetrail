use crate::{
    domain::NETWORK,
    history,
    token_story::{self, Story},
    web,
};
use axum::{
    Json, Router,
    extract::{ConnectInfo, Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, Uri, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::Arc,
    time::Instant,
};
use tokio::sync::Mutex;

pub(crate) use crate::history::token::{TokenPool as MarketChoice, TokenQuery as StoryQuery};
#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StoryResponse {
    pub summary: crate::investigation::Summary,
    pub story: Story,
    pub symbol: Option<String>,
    pub markets: Vec<MarketChoice>,
    pub catalog_fetched_at: i64,
    pub catalog_pages_examined: usize,
    pub selection: &'static str,
    pub event_index: Vec<EventPointer>,
}
#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EventPointer {
    pub event_id: String,
    pub fact_index: usize,
    pub kind: String,
    pub at: i64,
}

#[derive(Clone)]
struct App {
    history: Option<history::Client>,
    usage: Arc<Mutex<HashMap<(IpAddr, u8), Rate>>>,
    trusted_proxy: Option<IpAddr>,
}
struct Rate {
    since: Instant,
    used: usize,
}
fn json_api_routes() -> Router<App> {
    Router::new()
        .route("/v1/discovery", get(discovery_api))
        .route("/v1/stories/window", get(api))
        .route("/v1/stories/compare", get(compare_api))
        .route("/v1/stories/verify", get(verify_event))
        .route("/v1/openapi.json", get(openapi))
}

// Authentication and shared REST/MCP client limits belong to the agent gateway.
// Reuse the public handlers without also charging its browser per-IP budget.
pub(crate) fn agent_api(history: Option<history::Client>) -> Router {
    let state = App {
        history,
        usage: Arc::new(Mutex::new(HashMap::new())),
        trusted_proxy: None,
    };
    json_api_routes()
        .layer(middleware::from_fn(headers))
        .with_state(state)
}

pub fn app(history: Option<history::Client>, trusted_proxy: Option<IpAddr>) -> Router {
    let state = App {
        history,
        usage: Arc::new(Mutex::new(HashMap::new())),
        trusted_proxy,
    };
    json_api_routes()
        .route("/", get(page))
        .route("/stories", get(page))
        .route("/discover", get(discovery_page))
        .route("/compare", get(compare_page))
        .route("/history", get(|| async { web::history_page() }))
        .route(
            "/docs",
            get(|| async { web::docs_page("").expect("docs overview") }),
        )
        .route("/docs/{slug}", get(docs_page))
        .route(
            "/assets/pages.css",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
                    include_str!("assets/pages.css"),
                )
            }),
        )
        .route(
            "/assets/pages.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    include_str!("assets/pages.js"),
                )
            }),
        )
        .route("/healthz", get(|| async { StatusCode::OK }))
        .route(
            "/v1/health",
            get(|| async { envelope(json!({"status":"ok","product":"MemeTrail"})) }),
        )
        .route(
            "/assets/focus.mjs",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    include_str!("assets/focus.mjs"),
                )
            }),
        )
        .route(
            "/assets/discovery.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    include_str!("assets/discovery.js"),
                )
            }),
        )
        .route(
            "/assets/technical.css",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
                    include_str!("assets/technical.css"),
                )
            }),
        )
        .route(
            "/assets/technical.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    include_str!("assets/technical.js"),
                )
            }),
        )
        .route(
            "/assets/geist.woff2",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "font/woff2")],
                    include_bytes!("assets/geist.woff2").as_slice(),
                )
            }),
        )
        .route(
            "/assets/geist-mono.woff2",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "font/woff2")],
                    include_bytes!("assets/geist-mono.woff2").as_slice(),
                )
            }),
        )
        .route(
            "/assets/vendor/three-r187/three.module.js",
            get(|headers: HeaderMap| async move {
                vendored_module(
                    headers,
                    include_bytes!("assets/three.module.js"),
                    include_bytes!("assets/three.module.js.gz"),
                )
            }),
        )
        .route(
            "/assets/vendor/three-r187/three.core.js",
            get(|headers: HeaderMap| async move {
                vendored_module(
                    headers,
                    include_bytes!("assets/three.core.js"),
                    include_bytes!("assets/three.core.js.gz"),
                )
            }),
        )
        .route(
            "/assets/workbench.css",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
                    include_str!("assets/workbench.css"),
                )
            }),
        )
        .route(
            "/assets/workbench.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    include_str!("assets/workbench.js"),
                )
            }),
        )
        .route(
            "/assets/base.css",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
                    include_str!("assets/base.css"),
                )
            }),
        )
        .route(
            "/assets/stories.css",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
                    include_str!("assets/stories.css"),
                )
            }),
        )
        .route(
            "/assets/stories.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    include_str!("assets/stories.js"),
                )
            }),
        )
        .route(
            "/assets/investigation.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    include_str!("assets/investigation.js"),
                )
            }),
        )
        .route(
            "/assets/memetrail-mark.svg",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "image/svg+xml")],
                    include_str!("assets/memetrail-mark.svg"),
                )
            }),
        )
        .route(
            "/assets/lab.css",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
                    include_str!("assets/lab.css"),
                )
            }),
        )
        .route(
            "/assets/lab.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    include_str!("assets/lab.js"),
                )
            }),
        )
        .route(
            "/assets/newsreader.woff2",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "font/woff2")],
                    include_bytes!("assets/newsreader.woff2").as_slice(),
                )
            }),
        )
        .route(
            "/assets/newsreader-italic.woff2",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "font/woff2")],
                    include_bytes!("assets/newsreader-italic.woff2").as_slice(),
                )
            }),
        )
        .route(
            "/assets/inter.woff2",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "font/woff2")],
                    include_bytes!("assets/inter.woff2").as_slice(),
                )
            }),
        )
        .route(
            "/assets/jetbrains-mono.woff2",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "font/woff2")],
                    include_bytes!("assets/jetbrains-mono.woff2").as_slice(),
                )
            }),
        )
        .layer(middleware::from_fn_with_state(state.clone(), rate_limit))
        .layer(middleware::from_fn(headers))
        .with_state(state)
}
fn vendored_module(headers: HeaderMap, raw: &'static [u8], compressed: &'static [u8]) -> Response {
    let gzip = headers
        .get(header::ACCEPT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.split(',')
                .any(|part| part.trim().eq_ignore_ascii_case("gzip"))
        });
    let mut response = if gzip {
        ([(header::CONTENT_ENCODING, "gzip")], compressed).into_response()
    } else {
        raw.into_response()
    };
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/javascript; charset=utf-8"),
    );
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=31536000, immutable"),
    );
    response
        .headers_mut()
        .insert(header::VARY, HeaderValue::from_static("Accept-Encoding"));
    response
}
fn envelope(data: impl Serialize) -> Json<Value> {
    Json(
        json!({"data":data,"meta":{"network":NETWORK,"mode":"live","schemaVersion":"1","snapshotId":null,"asOf":null,"freshness":"unknown","warnings":[]}}),
    )
}
fn fault(fault: history::Fault) -> Response {
    let code = match fault {
        history::Fault::Network => "UNSUPPORTED_NETWORK",
        history::Fault::Input => "INVALID_INPUT",
        history::Fault::UnknownMint => "TOKEN_POOLS_NOT_RETURNED",
        history::Fault::UnlistedPool => "POOL_NOT_RETURNED",
        history::Fault::Busy => "HISTORY_RATE_LIMITED",
        history::Fault::Source => "HISTORY_SOURCE_UNAVAILABLE",
        history::Fault::Changed => "REPORT_CHANGED",
    };
    (
        fault.status(),
        Json(json!({"error":{"code":code,"message":fault.message(),"details":{}}})),
    )
        .into_response()
}
async fn load(app: &App, query: &StoryQuery) -> Result<StoryResponse, history::Fault> {
    query.validate(chrono::Utc::now().timestamp())?;
    let result = app
        .history
        .as_ref()
        .ok_or(history::Fault::Source)?
        .token_window(query)
        .await?;
    let story = token_story::analyze(
        &result.history,
        query.mint.as_deref().ok_or(history::Fault::Input)?,
    )
    .map_err(|_| history::Fault::Source)?;
    let event_index = story
        .facts
        .iter()
        .enumerate()
        .map(|(i, f)| EventPointer {
            event_id: f.event_id(&story.mint, &story.pool),
            fact_index: i,
            kind: f.kind().into(),
            at: f.at(),
        })
        .collect();
    Ok(StoryResponse {
        summary: crate::investigation::summarize(&story),
        event_index,
        story,
        symbol: result.catalog.symbol,
        markets: result.catalog.markets,
        catalog_fetched_at: result.catalog.fetched_at,
        catalog_pages_examined: result.catalog.pages_examined,
        selection: "One pool from the first 20 active pools returned by CoinGecko for this mint, ranked by its liquidity/24h-volume combination. Not token-wide coverage.",
    })
}
async fn api(
    State(app): State<App>,
    query: Result<Query<StoryQuery>, axum::extract::rejection::QueryRejection>,
) -> Response {
    let Ok(Query(query)) = query else {
        return fault(history::Fault::Input);
    };
    match load(&app, &query).await {
        Ok(report) => {
            let story = &report.story;
            let mut warnings = vec!["ONE_POOL_ONLY", "LIQUIDITY_NOT_REQUESTED"];
            if story.coverage.trade_coverage != crate::history::TradeCoverage::Complete {
                warnings.push("PARTIAL_OR_UNAVAILABLE_TRADES");
            }
            if !story.coverage.missing_hours.is_empty() {
                warnings.push("MISSING_HOURLY_CANDLES");
            }
            if !story.coverage.baseline_unavailable_hours.is_empty() {
                warnings.push("INSUFFICIENT_VOLUME_BASELINE");
            }
            let as_of =
                chrono::DateTime::from_timestamp(story.collected_at, 0).map(|t| t.to_rfc3339());
            Json(json!({"data":report,"meta":{"network":NETWORK,"mode":"live","schemaVersion":"2","snapshotId":null,"asOf":as_of,"freshness":if chrono::Utc::now().timestamp()-story.collected_at<=300 {"fresh"}else{"stale"},"freshnessMeaning":"time since the historical observations were fetched; not a live price","warnings":warnings}})).into_response()
        }
        Err(e) => fault(e),
    }
}
async fn page(
    uri: Uri,
    State(app): State<App>,
    query: Result<Query<StoryQuery>, axum::extract::rejection::QueryRejection>,
) -> Response {
    let Ok(Query(query)) = query else {
        return (
            StatusCode::BAD_REQUEST,
            web::stories(
                &StoryQuery::default(),
                None,
                Some("Check the mint address, Solana network and UTC time."),
            ),
        )
            .into_response();
    };
    if query.mint.is_none() {
        if query.pool.is_some()
            || query.end_utc.is_some()
            || query.hours.is_some()
            || query.network.as_deref().is_some_and(|n| n != NETWORK)
        {
            return (
                StatusCode::BAD_REQUEST,
                web::stories(&query, None, Some("Enter a Solana mint address to begin.")),
            )
                .into_response();
        }
        return if uri.path() == "/" {
            web::home()
        } else {
            web::investigate_start(&query, None)
        }
        .into_response();
    }
    match load(&app, &query).await {
        Ok(report) => web::stories(&query, Some(&report), None).into_response(),
        Err(e) => (e.status(), web::stories(&query, None, Some(e.message()))).into_response(),
    }
}
fn client_ip(request: &axum::extract::Request, trusted: Option<IpAddr>) -> Option<IpAddr> {
    let peer = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()?
        .0
        .ip()
        .to_canonical();
    if trusted != Some(peer) {
        return Some(peer);
    }
    let mut values = request.headers().get_all("x-forwarded-for").iter();
    let candidate = values
        .next()
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<IpAddr>().ok());
    if values.next().is_none() {
        candidate.map(|v| v.to_canonical()).or(Some(peer))
    } else {
        Some(peer)
    }
}
async fn rate_limit(
    State(app): State<App>,
    request: axum::extract::Request,
    next: Next,
) -> Response {
    let Some(ip) = client_ip(&request, app.trusted_proxy) else {
        return next.run(request).await;
    };
    let path = request.uri().path();
    if path.starts_with("/assets/") || path == "/healthz" {
        return next.run(request).await;
    }
    let verification = path == "/v1/stories/verify";
    let discovery = matches!(path, "/discover" | "/v1/discovery");
    let lookup = matches!(
        path,
        "/" | "/stories" | "/v1/stories/window" | "/compare" | "/v1/stories/compare"
    ) && Query::<HashMap<String, String>>::try_from_uri(request.uri())
        // Use the handler's query decoding semantics, including percent-encoded names.
        // Malformed queries must not provide an uncharged route to a lookup handler.
        .map_or(true, |Query(query)| query.contains_key("mint"));
    let now = Instant::now();
    let mut usage = app.usage.lock().await;
    if usage.len() >= 10000 {
        usage.retain(|_, v| now.duration_since(v.since).as_secs() < 60)
    }
    for (key, limit) in [(0, 60)]
        .into_iter()
        .chain(lookup.then_some((1, 6)))
        .chain(verification.then_some((2, 6)))
        .chain(discovery.then_some((3, 6)))
    {
        if !usage.contains_key(&(ip, key)) && usage.len() >= 10000 {
            return limited(&request);
        }
        let row = usage.entry((ip, key)).or_insert(Rate {
            since: now,
            used: 0,
        });
        if now.duration_since(row.since).as_secs() >= 60 {
            *row = Rate {
                since: now,
                used: 0,
            }
        }
        if row.used >= limit {
            return limited(&request);
        }
        row.used += 1;
    }
    drop(usage);
    next.run(request).await
}
fn limited(request: &axum::extract::Request) -> Response {
    let path = request.uri().path();
    let query = Query::<StoryQuery>::try_from_uri(request.uri())
        .map(|q| q.0)
        .unwrap_or_default();
    let mut response = if path == "/discover" {
        let q = Query::<crate::history::discovery::DiscoveryQuery>::try_from_uri(request.uri())
            .map(|q| q.0)
            .unwrap_or_default();
        (
            StatusCode::TOO_MANY_REQUESTS,
            web::discovery(
                &q,
                None,
                Some("Too many searches. Wait one minute and try again."),
            ),
        )
            .into_response()
    } else if path == "/compare" {
        let query = Query::<crate::history::compare::CompareQuery>::try_from_uri(request.uri())
            .map(|q| q.0)
            .unwrap_or_default();
        (
            StatusCode::TOO_MANY_REQUESTS,
            web::comparison(
                &query,
                None,
                Some("Too many lookups. Wait one minute and try again."),
            ),
        )
            .into_response()
    } else if matches!(path, "/" | "/stories") {
        (
            StatusCode::TOO_MANY_REQUESTS,
            web::stories(
                &query,
                None,
                Some("Too many lookups. Wait one minute and try again."),
            ),
        )
            .into_response()
    } else {
        fault(history::Fault::Busy)
    };
    response
        .headers_mut()
        .insert(header::RETRY_AFTER, HeaderValue::from_static("60"));
    response
}
async fn headers(request: axum::extract::Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let h = response.headers_mut();
    h.insert(header::CONTENT_SECURITY_POLICY,HeaderValue::from_static("default-src 'none'; script-src 'self'; connect-src 'self'; style-src 'self'; img-src 'self'; font-src 'self'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'"));
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    h.entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-store"));
    response
}
async fn openapi() -> Json<Value> {
    let parameters = |schema: Value, required: &[&str]| {
        schema["properties"].as_object().expect("query object").iter().map(|(name,field)|json!({"name":name,"in":"query","required":required.contains(&name.as_str()),"schema":field})).collect::<Vec<_>>()
    };
    let discovery = parameters(
        serde_json::to_value(schemars::schema_for!(
            crate::history::discovery::DiscoveryQuery
        ))
        .expect("discovery query"),
        &[],
    );
    let basic = parameters(
        serde_json::to_value(schemars::schema_for!(StoryQuery)).expect("query"),
        &["mint"],
    );
    let compare = parameters(
        serde_json::to_value(schemars::schema_for!(crate::history::compare::CompareQuery))
            .expect("query"),
        &["mint", "poolA", "poolB"],
    );
    let verify = parameters(
        serde_json::to_value(schemars::schema_for!(crate::history::verify::VerifyQuery))
            .expect("query"),
        &["mint", "pool", "endUtc", "hours", "eventId", "reportHash"],
    );
    let responses = json!({"200":{"description":"Observed result envelope; inspect coverage and per-field verification states"},"400":{"description":"Invalid input or unsupported network"},"404":{"description":"Mint/pool not in returned discovery"},"409":{"description":"Report changed or expired; reload before event check"},"429":{"description":"Local/provider request budget or rate limit"},"503":{"description":"Source unavailable"}});
    Json(
        json!({"openapi":"3.1.0","info":{"title":"MemeTrail investigation API","version":"2.1.0"},"paths":{
        "/v1/discovery":{"get":{"summary":"Find tokens from CoinGecko Solana-scoped search or trending pools","description":"First page only; provider metadata/ranking is not a memecoin classification, safety rating or historical ranking. No typing-triggered requests.","parameters":discovery,"responses":responses}},
        "/v1/stories/window":{"get":{"summary":"Observed Solana history, baseline, timeline and eventIndex","description":"eventIndex identifies facts by immutable eventId for per-event checks. Source data may be incomplete. Freshness describes fetch time, not a real-time price.","parameters":basic,"responses":responses}},
        "/v1/stories/compare":{"get":{"summary":"Compare two or three distinct discovered pools of the same mint","description":"Same closed UTC window and USD denomination; each row retains its own observations, missing hours and errors. Not all-market coverage.","parameters":compare,"responses":responses}},
        "/v1/stories/verify":{"get":{"summary":"Check one cached report-bound event","description":"No market refetch on verification. Derived math and finalized transaction context/token transfers are separate from unverified USD pricing and program-specific swap attribution.","parameters":verify,"responses":responses}}
        }}),
    )
}
#[cfg(test)]
mod tests;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ComparedPool {
    pub pool: String,
    pub venue: Option<String>,
    pub story: Option<token_story::Story>,
    pub observed_volume_usd: Option<String>,
    pub error: Option<String>,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ComparisonCatalog {
    pub markets: Vec<MarketChoice>,
    pub fetched_at: i64,
    pub source_pool: String,
    pub pages_examined: usize,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ComparisonReport {
    pub summary: crate::investigation::ComparisonSummary,
    pub mint: String,
    pub starts_at: i64,
    pub ends_at: i64,
    pub rows: Vec<ComparedPool>,
    pub catalog: Option<ComparisonCatalog>,
    pub source_scope: &'static str,
}
async fn load_comparison(
    app: &App,
    query: &crate::history::compare::CompareQuery,
) -> Result<ComparisonReport, history::Fault> {
    query.queries(chrono::Utc::now().timestamp())?;
    let result = app
        .history
        .as_ref()
        .ok_or(history::Fault::Source)?
        .compare(query)
        .await?;
    // Reuse an actual validated catalog already fetched for these outcomes.
    // Never union pools across independently fetched catalogs or invent choices.
    let catalog = result
        .outcomes
        .iter()
        .filter_map(|o| o.window.as_ref())
        .max_by_key(|w| w.catalog.fetched_at)
        .map(|w| ComparisonCatalog {
            markets: w.catalog.markets.clone(),
            fetched_at: w.catalog.fetched_at,
            source_pool: w.history.replay.pool.clone(),
            pages_examined: w.catalog.pages_examined,
        });
    let rows: Vec<ComparedPool> = result
        .outcomes
        .into_iter()
        .map(|o| {
            let venue = o.window.as_ref().and_then(|w| {
                w.catalog
                    .markets
                    .iter()
                    .find(|p| p.address == o.pool)
                    .and_then(|p| p.venue.clone())
            });
            let story = o
                .window
                .and_then(|w| token_story::analyze(&w.history, &result.mint).ok());
            let observed_volume_usd = story
                .as_ref()
                .filter(|s| !s.candles.is_empty())
                .map(|s| token_story::observed_volume(&s.candles));
            let error = if story.is_none() {
                Some(
                    o.error
                        .unwrap_or(history::Fault::Source)
                        .message()
                        .to_owned(),
                )
            } else {
                None
            };
            ComparedPool {
                pool: o.pool,
                venue,
                story,
                observed_volume_usd,
                error,
            }
        })
        .collect();
    Ok(ComparisonReport {
        summary: crate::investigation::compare(&rows),
        mint: result.mint,
        starts_at: result.starts_at,
        ends_at: result.ends_at,
        rows,
        catalog,
        source_scope: "Two or three selected discovered pools; not every pool or token-wide coverage. Missing source observations are not zero.",
    })
}
async fn compare_api(
    State(app): State<App>,
    query: Result<
        Query<crate::history::compare::CompareQuery>,
        axum::extract::rejection::QueryRejection,
    >,
) -> Response {
    let Ok(Query(q)) = query else {
        return fault(history::Fault::Input);
    };
    match load_comparison(&app, &q).await {
        Ok(r) => {
            let code = if r.rows.iter().any(|r| r.story.is_some()) {
                StatusCode::OK
            } else {
                StatusCode::SERVICE_UNAVAILABLE
            };
            (code, envelope(r)).into_response()
        }
        Err(e) => fault(e),
    }
}
async fn compare_page(
    State(app): State<App>,
    query: Result<
        Query<crate::history::compare::CompareQuery>,
        axum::extract::rejection::QueryRejection,
    >,
) -> Response {
    let Ok(Query(q)) = query else {
        return (
            StatusCode::BAD_REQUEST,
            web::comparison(
                &Default::default(),
                None,
                Some("Choose two or three distinct Solana pools."),
            ),
        )
            .into_response();
    };
    if q.pool_a.is_none() && q.pool_b.is_none() && q.pool_c.is_none() {
        if q.mint.is_none() {
            if q.end_utc.is_some()
                || q.hours.is_some()
                || q.network.as_deref().is_some_and(|n| n != NETWORK)
            {
                return (
                    StatusCode::BAD_REQUEST,
                    web::compare_start(&q, None, Some("Enter a Solana mint address to begin.")),
                )
                    .into_response();
            }
            return web::compare_start(&q, None, None).into_response();
        }
        let lookup = StoryQuery {
            mint: q.mint.clone(),
            pool: None,
            end_utc: q.end_utc.clone(),
            hours: q.hours,
            network: q.network.clone(),
        };
        return match load(&app, &lookup).await {
            Ok(report) => web::compare_start(&q, Some(&report), None).into_response(),
            Err(error) => (
                error.status(),
                web::compare_start(&q, None, Some(error.message())),
            )
                .into_response(),
        };
    }
    match load_comparison(&app, &q).await {
        Ok(r) => {
            let code = if r.rows.iter().any(|r| r.story.is_some()) {
                StatusCode::OK
            } else {
                StatusCode::SERVICE_UNAVAILABLE
            };
            (code, web::comparison(&q, Some(&r), None)).into_response()
        }
        Err(e) => (e.status(), web::comparison(&q, None, Some(e.message()))).into_response(),
    }
}

async fn verify_event(
    State(app): State<App>,
    query: Result<
        Query<crate::history::verify::VerifyQuery>,
        axum::extract::rejection::QueryRejection,
    >,
) -> Response {
    let Ok(Query(q)) = query else {
        return fault(history::Fault::Input);
    };
    if let Err(e) = q.validate(chrono::Utc::now().timestamp()) {
        return fault(e);
    }
    let Some(reader) = &app.history else {
        return fault(history::Fault::Source);
    };
    match reader.verify(&q).await {
        Ok(v) => envelope(v).into_response(),
        Err(e) => fault(e),
    }
}

async fn discovery_api(
    State(app): State<App>,
    query: Result<
        Query<crate::history::discovery::DiscoveryQuery>,
        axum::extract::rejection::QueryRejection,
    >,
) -> Response {
    let Ok(Query(q)) = query else {
        return fault(history::Fault::Input);
    };
    let q = match q.normalized() {
        Ok(q) => q,
        Err(e) => return fault(e),
    };
    let Some(reader) = &app.history else {
        return fault(history::Fault::Source);
    };
    match reader.discover(&q).await {
        Ok(data) => envelope(data).into_response(),
        Err(e) => fault(e),
    }
}
async fn discovery_page(
    State(app): State<App>,
    query: Result<
        Query<crate::history::discovery::DiscoveryQuery>,
        axum::extract::rejection::QueryRejection,
    >,
) -> Response {
    let q = match query {
        Ok(Query(q)) => q,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                web::discovery(
                    &Default::default(),
                    None,
                    Some("Check the search text and Solana network."),
                ),
            )
                .into_response();
        }
    };
    let q = match q.normalized() {
        Ok(q) => q,
        Err(e) => return (e.status(), web::discovery(&q, None, Some(e.message()))).into_response(),
    };
    let result = if let Some(reader) = app.history.as_ref() {
        reader.discover(&q).await
    } else {
        Err(history::Fault::Source)
    };
    match result {
        Ok(data) => web::discovery(&q, Some(&data), None).into_response(),
        Err(e) => (e.status(), web::discovery(&q, None, Some(e.message()))).into_response(),
    }
}

async fn docs_page(Path(slug): Path<String>) -> Response {
    match web::docs_page(&slug) {
        Some(page) => page.into_response(),
        None => (StatusCode::NOT_FOUND, "Documentation page not found").into_response(),
    }
}
