pub mod compare;
pub(crate) mod discovery;
pub(crate) mod token;
pub mod verify;
use crate::{
    domain::{Mode, NETWORK, is_solana_address, sha256},
    market::{MarketClient, MarketError},
    replay::{Case, HOUR},
};
use axum::{
    Json, Router,
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use chrono::{DateTime, NaiveDateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use std::{
    collections::VecDeque,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::{Mutex, Semaphore};
pub const MAX_HOURS: usize = 24;
const DEFAULT_HOURS: u8 = 24;
const MAX_AGE_SECONDS: i64 = 180 * 24 * HOUR;
const CACHE_TTL: Duration = Duration::from_secs(300);
const CACHE_CAPACITY: usize = 32;
const ENTITLEMENT_TTL: Duration = Duration::from_secs(3600);

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HistoryQuery {
    pub pool: String,
    pub end_utc: Option<String>,
    #[schemars(range(min = 1, max = 24))]
    pub hours: Option<u8>,
    pub network: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Window {
    pub pool: String,
    pub start: i64,
    pub end: i64,
}

impl HistoryQuery {
    pub(crate) fn validate(&self, now: i64) -> Result<Window, Fault> {
        if self
            .network
            .as_deref()
            .is_some_and(|value| value != NETWORK)
        {
            return Err(Fault::Network);
        }
        let hours = self.hours.unwrap_or(DEFAULT_HOURS);
        if !is_solana_address(&self.pool) || !(1..=MAX_HOURS as u8).contains(&hours) {
            return Err(Fault::Input);
        }
        let last_close = now.div_euclid(HOUR) * HOUR;
        let end = match self.end_utc.as_deref() {
            None | Some("") => last_close,
            Some(raw) => parse_utc_minute(raw).ok_or(Fault::Input)?.timestamp(),
        };
        let start = end - i64::from(hours) * HOUR;
        if end > last_close || start <= 0 || start < last_close - MAX_AGE_SECONDS || end % HOUR != 0
        {
            return Err(Fault::Input);
        }
        Ok(Window {
            pool: self.pool.clone(),
            start,
            end,
        })
    }
}

pub(crate) fn parse_utc_minute(raw: &str) -> Option<DateTime<Utc>> {
    if raw.len() != 16 {
        return None;
    }
    let date = NaiveDateTime::parse_from_str(raw, "%Y-%m-%dT%H:%M").ok()?;
    (date.format("%Y-%m-%dT%H:%M").to_string() == raw).then(|| date.and_utc())
}

impl Window {
    fn exact_query(&self) -> HistoryQuery {
        HistoryQuery {
            pool: self.pool.clone(),
            end_utc: DateTime::from_timestamp(self.end, 0)
                .map(|time| time.format("%Y-%m-%dT%H:%M").to_string()),
            hours: Some(((self.end - self.start) / HOUR) as u8),
            network: Some(NETWORK.into()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TradeCoverage {
    Complete,
    Partial,
    Unavailable,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct HistoricalWindow {
    pub replay: Case,
    pub price_mint: String,
    pub trade_coverage: TradeCoverage,
    pub observation_hash: String,
}

impl HistoricalWindow {
    pub(crate) fn seal(&mut self) {
        self.observation_hash = sha256(
            serde_json::to_vec(&(
                &self.replay.pool,
                self.replay.starts_at,
                self.replay.ends_at,
                &self.price_mint,
                &self.replay.candles,
                &self.replay.events,
                self.trade_coverage,
            ))
            .expect("serializable normalized market observations"),
        );
        self.replay.id = format!("window-{}", &self.observation_hash[..16]);
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Fault {
    Network,
    Input,
    UnknownMint,
    UnlistedPool,
    Busy,
    Source,
    Changed,
}

impl Fault {
    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::Network => "Only Solana Mainnet is supported.",
            Self::Input => {
                "Choose a Solana mint and a closed UTC hour, with a window of 1 to 24 hours in the past 180 days."
            }
            Self::UnknownMint => {
                "CoinGecko returned no indexed active pools for this Solana mint. This does not establish that the token has no market."
            }
            Self::UnlistedPool => {
                "The selected pool was not in the first 20 pools returned for this mint. Choose a returned pool or try without the pool filter."
            }
            Self::Busy => "History is busy or has reached its request budget. Try again later.",
            Self::Changed => {
                "This report changed or expired from the reader cache. Reload it before verifying an event."
            }
            Self::Source => "CoinGecko history is temporarily unavailable for this request.",
        }
    }

    pub(crate) fn status(self) -> StatusCode {
        match self {
            Self::Network | Self::Input => StatusCode::BAD_REQUEST,
            Self::UnknownMint | Self::UnlistedPool => StatusCode::NOT_FOUND,
            Self::Busy => StatusCode::TOO_MANY_REQUESTS,
            Self::Source => StatusCode::SERVICE_UNAVAILABLE,
            Self::Changed => StatusCode::CONFLICT,
        }
    }
}

impl From<MarketError> for Fault {
    fn from(error: MarketError) -> Self {
        match error {
            MarketError::Blocked(_) => Self::Busy,
            _ => Self::Source,
        }
    }
}

impl IntoResponse for Fault {
    fn into_response(self) -> Response {
        (self.status(), Json(self)).into_response()
    }
}

struct Market {
    client: MarketClient,
    checked: Option<Instant>,
}

impl Market {
    async fn check_entitlement(&mut self) -> Result<(), Fault> {
        if self
            .checked
            .is_none_or(|checked| checked.elapsed() >= ENTITLEMENT_TTL)
        {
            self.client.refresh_entitlement().await?;
            self.checked = Some(Instant::now());
        }
        Ok(())
    }
}
struct Reader {
    db: PgPool,
    market: Mutex<Market>,
    pending: Semaphore,
    token_cache: Mutex<VecDeque<token::Entry>>,
    discovery_cache: Mutex<VecDeque<discovery::Cached>>,
    verifier: Option<crate::rpc_evidence::Verifier>,
}
pub fn router(db: PgPool, key: &str, rpc: &str) -> Result<Router, MarketError> {
    let reader = Reader {
        db: db.clone(),
        verifier: Some(
            crate::rpc_evidence::Verifier::new(rpc).map_err(|_| MarketError::Configuration)?,
        ),
        market: Mutex::new(Market {
            client: MarketClient::new(key, db)?,
            checked: None,
        }),
        pending: Semaphore::new(crate::admission::MAX_PENDING),
        token_cache: Mutex::new(VecDeque::new()),
        discovery_cache: Mutex::new(VecDeque::new()),
    };
    Ok(Router::new()
        .route("/v1/health", get(health))
        .route("/token/window", get(token::serve))
        .route("/token/discover", get(discovery::serve))
        .route("/token/compare", get(compare::serve))
        .route("/token/verify", get(verify::serve))
        .with_state(Arc::new(reader)))
}
#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    origin: String,
}
#[derive(Debug)]
pub enum ClientFailure {
    InvalidHost,
    Http,
}
impl Client {
    pub fn new() -> Result<Self, ClientFailure> {
        let host = std::env::var("MEMETRAIL_HISTORY_HOST").unwrap_or_else(|_| "history".into());
        if host.is_empty()
            || host.len() > 63
            || !host
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            || host.starts_with('-')
            || host.ends_with('-')
        {
            return Err(ClientFailure::InvalidHost);
        }
        let origin = format!("http://{host}:3031");
        let http = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(100))
            .build()
            .map_err(|_| ClientFailure::Http)?;
        Ok(Self { http, origin })
    }
}

async fn health(State(reader): State<Arc<Reader>>) -> StatusCode {
    if sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(&reader.db)
        .await
        .is_ok()
    {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    }
}

#[cfg(test)]
fn synthetic_cached_reader() -> Reader {
    let db = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy("postgres://unit:unit@127.0.0.1/unit")
        .unwrap();
    let mut client = MarketClient::new("unit", db.clone()).unwrap();
    client.use_loopback("127.0.0.1:9".parse().unwrap());
    Reader {
        db,
        market: Mutex::new(Market {
            client,
            checked: Some(Instant::now()),
        }),
        pending: Semaphore::new(crate::admission::MAX_PENDING),
        token_cache: Mutex::new(VecDeque::new()),
        discovery_cache: Mutex::new(VecDeque::new()),
        verifier: None,
    }
}
