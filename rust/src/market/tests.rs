use super::*;
use serde_json::json;
#[test]
fn history_budget_and_monthly_reserve_fail_closed() {
    let limits = Limits {
        daily: 8000,
        rpm: 250,
        reserve_percent: 10,
        history_daily: 150,
    };
    assert_eq!(limits.reserve(1001), 101);
    let mut usage = RequestUsage {
        rolling_minute: 0,
        day_total: 0,
        history_today: 150,
        since_entitlement: 0,
    };
    let grant = Some(Entitlement {
        rpm: 250,
        remaining: 100,
        checked: Utc::now(),
    });
    assert_eq!(
        usage.blocked_by(RequestKind::History, &limits, grant),
        Some(CoinGeckoBlock::HistoryBudget)
    );
    usage.history_today = 0;
    usage.since_entitlement = 100;
    assert_eq!(
        usage.blocked_by(RequestKind::History, &limits, grant),
        Some(CoinGeckoBlock::MonthlyCreditReserve)
    );
    assert_eq!(
        usage.blocked_by(RequestKind::History, &limits, None),
        Some(CoinGeckoBlock::EntitlementUnverified)
    );
    usage.day_total = 8000;
    assert_eq!(
        usage.blocked_by(RequestKind::Entitlement, &limits, grant),
        Some(CoinGeckoBlock::DailyBudget)
    );
}
#[test]
fn rate_hint_and_decimal_errors_are_not_silently_accepted() {
    assert_eq!(
        retry_action(
            Some(StatusCode::TOO_MANY_REQUESTS),
            true,
            Duration::from_millis(1),
            Duration::from_secs(60)
        ),
        Err(MarketError::Blocked(CoinGeckoBlock::Upstream429))
    );
    for text in ["NaN", "-1", "1e9", "01.2", ""] {
        assert!(decimal(&json!(text)).is_none())
    }
    assert_eq!(
        decimal(&json!("0.1234567890123456789")).as_deref(),
        Some("0.1234567890123456789")
    );
}
async fn isolated_quota_tables() -> PgPool {
    let url =
        std::env::var("MEMETRAIL_TEST_DATABASE_URL").expect("database test URL is configured");
    let db = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .unwrap();
    sqlx::raw_sql("
            CREATE TEMP TABLE provider_cooldowns (provider text PRIMARY KEY, not_before timestamptz NOT NULL);
            CREATE TEMP TABLE quota_attempts (id uuid PRIMARY KEY, provider text NOT NULL, attempted_at timestamptz,
                kind text NOT NULL, status integer, settled_at timestamptz);
            CREATE TEMP TABLE quota_usage (date date NOT NULL, provider text NOT NULL, attempts integer,
                successes integer NOT NULL DEFAULT 0, estimated_credits integer NOT NULL DEFAULT 0, updated_at timestamptz, PRIMARY KEY (date,provider));
        ").execute(&db).await.unwrap();
    db
}

#[tokio::test]
#[ignore = "requires PostgreSQL and MEMETRAIL_TEST_DATABASE_URL"]
async fn authorization_recovers_only_after_a_verified_entitlement() {
    use axum::{Json, Router, routing::get};
    use std::{
        collections::VecDeque,
        sync::{Arc, Mutex},
    };

    let valid = json!({
        "rate_limit_request_per_minute": 60,
        "monthly_call_credit": 1000,
        "current_remaining_monthly_calls": 900,
        "api_key_rate_limit_request_per_minute": 30,
        "api_key_monthly_call_credit": 1000,
        "api_key_current_total_monthly_calls": 50
    });
    let mut exhausted = valid.clone();
    exhausted["current_remaining_monthly_calls"] = json!(100);
    let replies = Arc::new(Mutex::new(VecDeque::from([
        (StatusCode::OK, valid.clone()),
        (StatusCode::SERVICE_UNAVAILABLE, Value::Null),
        (StatusCode::OK, json!({})),
        (StatusCode::OK, exhausted),
        (StatusCode::OK, valid),
    ])));
    let queued = replies.clone();
    let market_status = Arc::new(Mutex::new(StatusCode::FORBIDDEN));
    let market_reply = market_status.clone();
    let server = Router::new()
        .route(
            "/key",
            get(move || {
                let reply = queued
                    .lock()
                    .unwrap()
                    .pop_front()
                    .expect("expected entitlement call");
                async move { (reply.0, Json(reply.1)) }
            }),
        )
        .route(
            "/onchain/networks/solana/pools",
            get(move || {
                let status = *market_reply.lock().unwrap();
                async move { (status, Json(json!({"data":[]}))) }
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let task = tokio::spawn(async move { axum::serve(listener, server).await.unwrap() });
    let db = isolated_quota_tables().await;
    let mut client = MarketClient::new("loopback-only-test-key", db.clone()).unwrap();
    client.use_loopback(address);
    let path = "/onchain/networks/solana/pools";

    client.refresh_entitlement().await.unwrap();
    assert_eq!(
        client
            .get(path, &[], RequestKind::History)
            .await
            .unwrap_err(),
        MarketError::Http(403)
    );
    for error in [
        MarketError::Http(503),
        MarketError::Schema,
        MarketError::Blocked(CoinGeckoBlock::MonthlyCreditReserve),
    ] {
        assert_eq!(
            client.refresh_entitlement().await,
            Err(MarketError::Circuit)
        );
        client.auth_recheck_after = Some(Instant::now());
        assert_eq!(
            client.get(path, &[], RequestKind::History).await,
            Err(MarketError::Circuit)
        );
        assert_eq!(client.refresh_entitlement().await, Err(error));
    }
    assert_eq!(
        client.refresh_entitlement().await,
        Err(MarketError::Circuit)
    );
    client.auth_recheck_after = Some(Instant::now());
    client.refresh_entitlement().await.unwrap();
    *market_status.lock().unwrap() = StatusCode::OK;
    assert!(client.get(path, &[], RequestKind::History).await.is_ok());
    assert!(replies.lock().unwrap().is_empty());
    let attempts: Vec<(String, i32)> =
        sqlx::query_as("SELECT kind,status FROM quota_attempts ORDER BY attempted_at")
            .fetch_all(&db)
            .await
            .unwrap();
    assert_eq!(
        attempts,
        [
            ("entitlement".into(), 200),
            ("history".into(), 403),
            ("entitlement".into(), 503),
            ("entitlement".into(), 200),
            ("entitlement".into(), 200),
            ("entitlement".into(), 200),
            ("history".into(), 200),
        ]
    );
    task.abort();
}

#[tokio::test]
#[ignore = "explicit operator check; tracked real /key request, requires private env"]
async fn operator_reads_actual_entitlement_without_exposing_key() {
    assert_eq!(
        std::env::var("MEMETRAIL_OPERATOR_ENTITLEMENT_CHECK").as_deref(),
        Ok("1")
    );
    let db = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("DATABASE_URL").expect("private quota URL configured"))
        .await;
    assert!(db.is_ok(), "private quota connection failed");
    let mut client = MarketClient::new(
        &std::env::var("COINGECKO_PRO_API_KEY").expect("private key configured"),
        db.unwrap(),
    )
    .unwrap();
    let raw = client.get("/key", &[], RequestKind::Entitlement).await;
    assert!(raw.is_ok(), "entitlement request failed");
    let raw = raw.unwrap();
    let fields = [
        "plan",
        "rate_limit_request_per_minute",
        "monthly_call_credit",
        "current_total_monthly_calls",
        "current_remaining_monthly_calls",
        "api_key_rate_limit_request_per_minute",
        "api_key_monthly_call_credit",
        "api_key_current_total_monthly_calls",
    ];
    let value: serde_json::Map<String, Value> = fields
        .iter()
        .filter_map(|k| raw.get(*k).map(|v| ((*k).into(), v.clone())))
        .collect();
    println!("ENTITLEMENT_SUMMARY={}", serde_json::Value::Object(value));
}

#[test]
fn approved_600_limit_is_not_a_counter_reset() {
    let limits = Limits {
        daily: 8000,
        rpm: 250,
        reserve_percent: 10,
        history_daily: 600,
    };
    let grant = Some(Entitlement {
        rpm: 250,
        remaining: 1000,
        checked: Utc::now(),
    });
    let mut usage = RequestUsage {
        rolling_minute: 0,
        day_total: 599,
        history_today: 599,
        since_entitlement: 0,
    };
    assert_eq!(usage.blocked_by(RequestKind::History, &limits, grant), None);
    usage.history_today = 600;
    assert_eq!(
        usage.blocked_by(RequestKind::History, &limits, grant),
        Some(CoinGeckoBlock::HistoryBudget)
    );
}
