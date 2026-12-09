//! M18 fault fixtures only: loopback HTTP and session-local PostgreSQL TEMP tables.
//! These tests never call CoinGecko and are not evidence of live provider behavior.
use super::*;
use axum::{Json, Router, routing::get};
use serde_json::json;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

const PATH: &str = "/onchain/networks/solana/pools";

async fn isolated_db() -> PgPool {
    let url = std::env::var("MEMETRAIL_TEST_DATABASE_URL")
        .expect("isolated PostgreSQL fixture requires MEMETRAIL_TEST_DATABASE_URL");
    // One non-expiring connection preserves TEMP-table shadowing throughout a test.
    let db = sqlx::postgres::PgPoolOptions::new()
        .min_connections(1)
        .max_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .connect(&url)
        .await
        .expect("fixture PostgreSQL connection failed");
    sqlx::raw_sql(
        "CREATE TEMP TABLE provider_cooldowns (provider text PRIMARY KEY, not_before timestamptz NOT NULL);
         CREATE TEMP TABLE quota_attempts (id uuid PRIMARY KEY, provider text NOT NULL,
            attempted_at timestamptz, kind text NOT NULL, status integer, settled_at timestamptz);
         CREATE TEMP TABLE quota_usage (date date NOT NULL, provider text NOT NULL, attempts integer,
            successes integer NOT NULL DEFAULT 0, estimated_credits integer NOT NULL DEFAULT 0,
            updated_at timestamptz, PRIMARY KEY (date,provider));",
    )
    .execute(&db)
    .await
    .unwrap();
    for table in ["quota_attempts", "quota_usage", "provider_cooldowns"] {
        let temporary: bool = sqlx::query_scalar(
            "SELECT relpersistence='t' AND relnamespace=pg_my_temp_schema()
             FROM pg_class WHERE oid=to_regclass($1)",
        )
        .bind(table)
        .fetch_one(&db)
        .await
        .unwrap();
        assert!(
            temporary,
            "quota fixture must resolve to a session TEMP table"
        );
    }
    db
}

async fn serve(router: Router) -> (std::net::SocketAddr, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (address, task)
}

fn client(db: &PgPool, address: std::net::SocketAddr) -> MarketClient {
    let mut client = MarketClient::new("loopback-only-fixture-key", db.clone()).unwrap();
    client.use_loopback(address);
    client.limits = Limits {
        daily: 8000,
        rpm: 250,
        reserve_percent: 10,
        history_daily: 8000,
    };
    client.entitlement = Some(Entitlement {
        rpm: 250,
        remaining: 10000,
        checked: Utc::now(),
    });
    client
}

async fn ledger(db: &PgPool) -> (i64, i64, i64, i64) {
    sqlx::query_as(
        "SELECT count(*), count(*) FILTER(WHERE settled_at IS NOT NULL),
         coalesce((SELECT sum(successes) FROM pg_temp.quota_usage),0)::bigint,
         coalesce((SELECT sum(estimated_credits) FROM pg_temp.quota_usage),0)::bigint
         FROM pg_temp.quota_attempts",
    )
    .fetch_one(db)
    .await
    .unwrap()
}

async fn assert_attempts(db: &PgPool, expected: i64, status: Option<i32>) {
    assert_eq!(ledger(db).await, (expected, expected, 0, 0));
    let (usage, statuses): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT sum(attempts)::bigint FROM pg_temp.quota_usage),
         count(*) FILTER(WHERE status IS NOT DISTINCT FROM $1)
         FROM pg_temp.quota_attempts",
    )
    .bind(status)
    .fetch_one(db)
    .await
    .unwrap();
    assert_eq!((usage, statuses), (expected, expected));
}

#[tokio::test]
#[ignore = "PostgreSQL TEMP/loopback fixture; requires MEMETRAIL_TEST_DATABASE_URL"]
async fn unavailable_provider_retries_and_accounts_for_all_three_attempts() {
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let router = Router::new().route(
        PATH,
        get(move || {
            seen.fetch_add(1, Ordering::SeqCst);
            async { StatusCode::SERVICE_UNAVAILABLE }
        }),
    );
    let (address, task) = serve(router).await;
    let db = isolated_db().await;
    let mut client = client(&db, address);
    assert_eq!(
        client.get(PATH, &[], RequestKind::History).await,
        Err(MarketError::Http(503))
    );
    assert_eq!(calls.load(Ordering::SeqCst), 3);
    assert_attempts(&db, 3, Some(503)).await;
    task.abort();
}

#[tokio::test]
#[ignore = "PostgreSQL TEMP/loopback fixture; requires MEMETRAIL_TEST_DATABASE_URL"]
async fn slow_provider_times_out_without_success_or_untracked_retries() {
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let router = Router::new().route(
        PATH,
        get(move || {
            seen.fetch_add(1, Ordering::SeqCst);
            async {
                tokio::time::sleep(Duration::from_millis(500)).await;
                Json(json!({"data": []}))
            }
        }),
    );
    let (address, task) = serve(router).await;
    let db = isolated_db().await;
    let mut client = client(&db, address);
    // Short fixture timeout exercises the installed reqwest error path quickly.
    client.http = Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_millis(80))
        .build()
        .unwrap();
    let started = Instant::now();
    assert_eq!(
        client.get(PATH, &[], RequestKind::History).await,
        Err(MarketError::Transport)
    );
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(calls.load(Ordering::SeqCst), 3);
    assert_attempts(&db, 3, None).await;
    task.abort();
}

#[tokio::test]
#[ignore = "PostgreSQL TEMP/loopback fixture; requires MEMETRAIL_TEST_DATABASE_URL"]
async fn offline_provider_keeps_failed_attempts_in_the_quota_ledger() {
    // A bound but unserved listener gives deterministic local transport timeouts,
    // without releasing a port that another parallel test could accidentally use.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let db = isolated_db().await;
    let mut client = client(&db, listener.local_addr().unwrap());
    client.http = Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_millis(80))
        .build()
        .unwrap();
    assert_eq!(
        client.get(PATH, &[], RequestKind::History).await,
        Err(MarketError::Transport)
    );
    assert_attempts(&db, 3, None).await;
    drop(listener);
}

#[tokio::test]
#[ignore = "PostgreSQL TEMP/loopback fixture; requires MEMETRAIL_TEST_DATABASE_URL"]
async fn upstream_429_cooldown_survives_a_new_client_and_expires_without_reset() {
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let router = Router::new().route(
        PATH,
        get(move || {
            let call = seen.fetch_add(1, Ordering::SeqCst);
            async move {
                if call == 0 {
                    (
                        StatusCode::TOO_MANY_REQUESTS,
                        [("retry-after", "60")],
                        Json(json!({})),
                    )
                } else {
                    (
                        StatusCode::OK,
                        [("retry-after", "0")],
                        Json(json!({"data": []})),
                    )
                }
            }
        }),
    );
    let (address, task) = serve(router).await;
    let db = isolated_db().await;
    let mut first = client(&db, address);
    assert_eq!(
        first.get(PATH, &[], RequestKind::History).await,
        Err(MarketError::Blocked(CoinGeckoBlock::Upstream429))
    );
    assert_attempts(&db, 1, Some(429)).await;
    let cooldown: DateTime<Utc> = sqlx::query_scalar(
        "SELECT not_before FROM pg_temp.provider_cooldowns WHERE provider='coingecko'",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(cooldown > Utc::now() + chrono::Duration::seconds(50));
    // A shorter later deferral may never shorten the existing provider cooldown.
    first.defer_requests(Duration::from_secs(1)).await.unwrap();
    let preserved: DateTime<Utc> = sqlx::query_scalar(
        "SELECT not_before FROM pg_temp.provider_cooldowns WHERE provider='coingecko'",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(preserved, cooldown);
    drop(first);
    let mut restarted = client(&db, address);
    for kind in [RequestKind::History, RequestKind::Entitlement] {
        assert_eq!(
            restarted.get(PATH, &[], kind).await,
            Err(MarketError::Blocked(CoinGeckoBlock::ProviderCooldown))
        );
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_attempts(&db, 1, Some(429)).await;
    // Expire only the fixture TEMP row, keeping every quota attempt intact.
    sqlx::query("UPDATE pg_temp.provider_cooldowns SET not_before=now()-interval '1 second'")
        .execute(&db)
        .await
        .unwrap();
    restarted
        .get(PATH, &[], RequestKind::History)
        .await
        .unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(ledger(&db).await, (2, 2, 1, 1));
    let id: Uuid = sqlx::query_scalar("SELECT id FROM pg_temp.quota_attempts WHERE status=200")
        .fetch_one(&db)
        .await
        .unwrap();
    restarted.settle(id, Some(StatusCode::OK)).await.unwrap();
    assert_eq!(ledger(&db).await, (2, 2, 1, 1), "settlement is idempotent");
    task.abort();
}

fn quota(remaining: i64, key_used: i64) -> Value {
    json!({
        "rate_limit_request_per_minute": 500,
        "monthly_call_credit": 1001,
        "current_remaining_monthly_calls": remaining,
        "api_key_rate_limit_request_per_minute": 300,
        "api_key_monthly_call_credit": 1001,
        "api_key_current_total_monthly_calls": key_used
    })
}

#[tokio::test]
#[ignore = "PostgreSQL TEMP/loopback fixture; requires MEMETRAIL_TEST_DATABASE_URL"]
async fn monthly_account_and_key_reserve_allow_exactly_one_last_tracked_attempt() {
    // ceil(1001 * 10%) = 101; independently exercise account/key as tighter grant.
    for entitlement in [quota(102, 0), quota(1001, 899)] {
        let router = Router::new()
            .route(
                "/key",
                get(move || {
                    let response = entitlement.clone();
                    async move { Json(response) }
                }),
            )
            .route(PATH, get(|| async { Json(json!({"data": []})) }));
        let (address, task) = serve(router).await;
        let db = isolated_db().await;
        let mut client = client(&db, address);
        client.entitlement = None;
        client.refresh_entitlement().await.unwrap();
        let grant = client.entitlement.unwrap();
        assert_eq!((grant.rpm, grant.remaining), (250, 1));
        client.get(PATH, &[], RequestKind::History).await.unwrap();
        assert_eq!(
            client.get(PATH, &[], RequestKind::History).await,
            Err(MarketError::Blocked(CoinGeckoBlock::MonthlyCreditReserve))
        );
        assert_eq!(ledger(&db).await, (2, 2, 2, 1));
        // An object replacement using the same grant cannot bypass the ledger.
        let mut replacement = self::client(&db, address);
        replacement.entitlement = Some(grant);
        assert_eq!(
            replacement.get(PATH, &[], RequestKind::History).await,
            Err(MarketError::Blocked(CoinGeckoBlock::MonthlyCreditReserve))
        );
        assert_eq!(ledger(&db).await, (2, 2, 2, 1));
        task.abort();
    }
}

#[tokio::test]
#[ignore = "PostgreSQL TEMP/loopback fixture; requires MEMETRAIL_TEST_DATABASE_URL"]
async fn monthly_reserve_exact_boundary_rejects_account_or_key_entitlement() {
    for entitlement in [quota(101, 0), quota(1001, 900)] {
        let calls = Arc::new(AtomicUsize::new(0));
        let seen = calls.clone();
        let router = Router::new().route(
            "/key",
            get(move || {
                seen.fetch_add(1, Ordering::SeqCst);
                let response = entitlement.clone();
                async move { Json(response) }
            }),
        );
        let (address, task) = serve(router).await;
        let db = isolated_db().await;
        let mut client = client(&db, address);
        client.entitlement = None;
        assert_eq!(
            client.refresh_entitlement().await,
            Err(MarketError::Blocked(CoinGeckoBlock::MonthlyCreditReserve))
        );
        assert!(client.entitlement.is_none());
        assert_eq!(
            client.get(PATH, &[], RequestKind::History).await,
            Err(MarketError::Blocked(CoinGeckoBlock::EntitlementUnverified))
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(ledger(&db).await, (1, 1, 1, 0));
        task.abort();
    }
}

#[tokio::test]
#[ignore = "PostgreSQL TEMP/loopback fixture; requires MEMETRAIL_TEST_DATABASE_URL"]
async fn daily_and_rolling_limits_block_before_any_untracked_request() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    for (cap, reason) in [
        (2, CoinGeckoBlock::DailyBudget),
        (250, CoinGeckoBlock::RollingMinute),
    ] {
        let db = isolated_db().await;
        let mut client = client(&db, listener.local_addr().unwrap());
        client.limits.daily = if cap == 2 { 2 } else { 8000 };
        for _ in 0..cap {
            client.reserve(RequestKind::History).await.unwrap();
        }
        let before = ledger(&db).await;
        assert_eq!(before, (cap, 0, 0, 0));
        assert_eq!(
            client.get(PATH, &[], RequestKind::History).await,
            Err(MarketError::Blocked(reason))
        );
        assert_eq!(ledger(&db).await, before);
        let usage: i64 =
            sqlx::query_scalar("SELECT sum(attempts)::bigint FROM pg_temp.quota_usage")
                .fetch_one(&db)
                .await
                .unwrap();
        assert_eq!(usage, cap);
    }
}

#[tokio::test]
#[ignore = "PostgreSQL TEMP/loopback fixture; requires MEMETRAIL_TEST_DATABASE_URL"]
async fn failed_attempt_also_consumes_last_monthly_credit_before_retry() {
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let router = Router::new().route(
        PATH,
        get(move || {
            seen.fetch_add(1, Ordering::SeqCst);
            async { StatusCode::SERVICE_UNAVAILABLE }
        }),
    );
    let (address, task) = serve(router).await;
    let db = isolated_db().await;
    let mut client = client(&db, address);
    client.entitlement.as_mut().unwrap().remaining = 1;
    assert_eq!(
        client.get(PATH, &[], RequestKind::History).await,
        Err(MarketError::Blocked(CoinGeckoBlock::MonthlyCreditReserve))
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_attempts(&db, 1, Some(503)).await;
    task.abort();
}

#[tokio::test]
#[ignore = "PostgreSQL TEMP/loopback fixture; requires MEMETRAIL_TEST_DATABASE_URL"]
async fn short_429_retry_is_bounded_and_every_attempt_is_persisted() {
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let router = Router::new().route(
        PATH,
        get(move || {
            seen.fetch_add(1, Ordering::SeqCst);
            async { (StatusCode::TOO_MANY_REQUESTS, [("retry-after", "0")]) }
        }),
    );
    let (address, task) = serve(router).await;
    let db = isolated_db().await;
    let mut client = client(&db, address);
    assert_eq!(
        client.get(PATH, &[], RequestKind::History).await,
        Err(MarketError::Blocked(CoinGeckoBlock::Upstream429))
    );
    assert_eq!(calls.load(Ordering::SeqCst), 3);
    assert_attempts(&db, 3, Some(429)).await;
    assert_eq!(
        client.get(PATH, &[], RequestKind::History).await,
        Err(MarketError::Blocked(CoinGeckoBlock::ProviderCooldown))
    );
    assert_attempts(&db, 3, Some(429)).await;
    task.abort();
}

#[tokio::test]
#[ignore = "PostgreSQL TEMP/loopback fixture; requires MEMETRAIL_TEST_DATABASE_URL"]
async fn numeric_precision_survives_http_json_and_quota_accounting() {
    let db = isolated_db().await;
    let body = format!(
        r#"{{"meta":{{"base":{{"address":"{}"}},"quote":{{"address":"{}"}}}},"data":{{"attributes":{{"ohlcv_list":[[1800000000,1.0000000000000001,2,0.5,1.1,9007199254740993.1]]}}}}}}"#,
        crate::domain::WSOL,
        crate::domain::USDC_MINT
    );
    let router = Router::new().route(
        PATH,
        get(move || {
            let body = body.clone();
            async move {
                (
                    [(axum::http::header::CONTENT_TYPE, "application/json")],
                    body,
                )
            }
        }),
    );
    let (address, task) = serve(router).await;
    let raw = client(&db, address)
        .get(PATH, &[], RequestKind::History)
        .await
        .unwrap();
    let window = crate::history::Window {
        pool: crate::replay::PROBE_POOL.into(),
        start: 1800000000,
        end: 1800003600,
    };
    let (mint, candles) = crate::replay::window_candles(
        &raw,
        &window,
        [crate::domain::WSOL, crate::domain::USDC_MINT],
        1800003600,
    )
    .unwrap();
    assert_eq!(mint, crate::domain::WSOL);
    assert_eq!(candles.len(), 1);
    assert_eq!(candles[0].open, "1.0000000000000001");
    assert_eq!(candles[0].volume, "9007199254740993.1");
    assert_eq!(ledger(&db).await, (1, 1, 1, 1));
    task.abort();
}

#[tokio::test]
#[ignore = "PostgreSQL TEMP/loopback fixture; requires MEMETRAIL_TEST_DATABASE_URL"]
async fn stability_market_caps_body_and_preserves_counted_attempt() {
    let db = isolated_db().await;
    let body = format!(r#"{{"padding":"{}"}}"#, "x".repeat(2 * 1024 * 1024));
    let router = Router::new().route(
        PATH,
        get(move || {
            let b = body.clone();
            async move { b }
        }),
    );
    let (address, task) = serve(router).await;
    let result = client(&db, address)
        .get(PATH, &[], RequestKind::History)
        .await;
    task.abort();
    assert!(
        matches!(result, Err(MarketError::Schema)),
        "oversized successful provider JSON must be rejected"
    );
    assert_eq!(
        ledger(&db).await,
        (1, 1, 1, 1),
        "response failure never refunds the attempted request"
    );
}
#[tokio::test]
#[ignore = "PostgreSQL TEMP/loopback fixture; requires MEMETRAIL_TEST_DATABASE_URL"]
async fn stability_lock_timeout_never_calls_provider_and_recovers() {
    let db = isolated_db().await;
    let blocker = PgPool::connect(&std::env::var("MEMETRAIL_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let mut held = blocker.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(55108,3)")
        .execute(&mut *held)
        .await
        .unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let router = Router::new().route(
        PATH,
        get(move || {
            count.fetch_add(1, Ordering::SeqCst);
            async { Json(json!({})) }
        }),
    );
    let (address, task) = serve(router).await;
    let mut client = client(&db, address);
    let result = tokio::time::timeout(
        Duration::from_secs(3),
        client.get(PATH, &[], RequestKind::History),
    )
    .await;
    held.rollback().await.unwrap();
    assert!(
        matches!(result, Ok(Err(MarketError::Storage))),
        "blocked reservation must fail within its lock budget"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_eq!(ledger(&db).await, (0, 0, 0, 0));
    assert!(
        client.get(PATH, &[], RequestKind::History).await.is_ok(),
        "pool must recover after rollback"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    task.abort();
}

#[tokio::test]
#[ignore = "PostgreSQL TEMP/loopback fixture; requires MEMETRAIL_TEST_DATABASE_URL"]
async fn stability_sql_deadlines_are_local_and_statement_failure_rolls_back() {
    let db = isolated_db().await;
    let (address, task) = serve(Router::new()).await;
    let client = client(&db, address);
    let before: String = sqlx::query_scalar("SHOW statement_timeout")
        .fetch_one(&db)
        .await
        .unwrap();
    let mut tx = client.quota_transaction().await.unwrap();
    let (statement,lock,idle):(String,String,String)=sqlx::query_as("SELECT current_setting('statement_timeout'),current_setting('lock_timeout'),current_setting('idle_in_transaction_session_timeout')").fetch_one(&mut *tx).await.unwrap();
    assert_eq!(
        (statement.as_str(), lock.as_str(), idle.as_str()),
        ("5s", "1s", "10s")
    );
    assert!(
        sqlx::query("SELECT pg_sleep(6)")
            .execute(&mut *tx)
            .await
            .is_err()
    );
    tx.rollback().await.unwrap();
    let after: String = sqlx::query_scalar("SHOW statement_timeout")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(before, after);
    assert_eq!(ledger(&db).await, (0, 0, 0, 0));
    task.abort();
}
