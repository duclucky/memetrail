use crate::{
    domain::is_solana_address,
    provider::{retry_hint, secure_client},
};
use chrono::{DateTime, Utc};
use reqwest::{Client, StatusCode};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgPool;
use std::{
    env,
    time::{Duration, Instant},
};
use uuid::Uuid;
const PRO: &str = "https://pro-api.coingecko.com/api/v3";
const SOLANA: &str = "/onchain/networks/solana";
const AUTH_RECHECK_DELAY: Duration = Duration::from_secs(300);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarketError {
    Configuration,
    Transport,
    Blocked(CoinGeckoBlock),
    Circuit,
    Schema,
    Storage,
    Http(u16),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CoinGeckoBlock {
    RollingMinute,
    DailyBudget,
    HistoryBudget,
    MonthlyCreditReserve,
    EntitlementUnverified,
    ProviderCooldown,
    Upstream429,
}
#[derive(Clone, Copy)]
struct Entitlement {
    rpm: i64,
    remaining: i64,
    checked: DateTime<Utc>,
}

struct Limits {
    daily: i64,
    rpm: i64,
    reserve_percent: i64,
    history_daily: i64,
}

impl Limits {
    fn from_env() -> Result<Self, MarketError> {
        let read = |name, default, range: std::ops::RangeInclusive<i64>| {
            let value = match env::var(name) {
                Ok(value) => value.parse().map_err(|_| MarketError::Configuration)?,
                Err(env::VarError::NotPresent) => default,
                Err(_) => return Err(MarketError::Configuration),
            };
            range
                .contains(&value)
                .then_some(value)
                .ok_or(MarketError::Configuration)
        };
        Ok(Self {
            daily: read("CG_DAILY_LIMIT", 8000, 1..=8000)?,
            rpm: read("CG_RPM_LIMIT", 250, 1..=250)?,
            reserve_percent: read("CG_RESERVE_PERCENT", 10, 10..=99)?,
            history_daily: read("CG_HISTORY_DAILY_LIMIT", 150, 1..=8000)?,
        })
    }

    fn reserve(&self, monthly: i64) -> i64 {
        ((i128::from(monthly) * i128::from(self.reserve_percent) + 99) / 100) as i64
    }
}
struct RequestUsage {
    rolling_minute: i64,
    day_total: i64,
    history_today: i64,
    since_entitlement: i64,
}
impl RequestUsage {
    fn blocked_by(
        &self,
        kind: RequestKind,
        limits: &Limits,
        entitlement: Option<Entitlement>,
    ) -> Option<CoinGeckoBlock> {
        use CoinGeckoBlock as Block;
        if self.rolling_minute >= entitlement.map_or(limits.rpm, |g| g.rpm) {
            return Some(Block::RollingMinute);
        }
        if self.day_total >= limits.daily {
            return Some(Block::DailyBudget);
        }
        if matches!(kind, RequestKind::Entitlement) {
            return None;
        }
        if self.history_today >= limits.history_daily {
            return Some(Block::HistoryBudget);
        }
        match entitlement {
            None => Some(Block::EntitlementUnverified),
            Some(g) if self.since_entitlement >= g.remaining => Some(Block::MonthlyCreditReserve),
            Some(_) => None,
        }
    }
}
pub struct MarketClient {
    http: Client,
    #[cfg(test)]
    test_origin: Option<String>,
    key: reqwest::header::HeaderValue,
    db: PgPool,
    entitlement: Option<Entitlement>,
    auth_recheck_after: Option<Instant>,
    limits: Limits,
}
#[derive(Clone, Copy)]
enum RequestKind {
    Entitlement,
    History,
}
impl RequestKind {
    fn name(self) -> &'static str {
        match self {
            Self::Entitlement => "entitlement",
            Self::History => "history",
        }
    }
}
#[derive(Deserialize)]
struct Quota {
    rate_limit_request_per_minute: i64,
    monthly_call_credit: i64,
    current_remaining_monthly_calls: i64,
    api_key_rate_limit_request_per_minute: i64,
    api_key_monthly_call_credit: i64,
    api_key_current_total_monthly_calls: i64,
}

impl MarketClient {
    pub fn new(key: &str, db: PgPool) -> Result<Self, MarketError> {
        let limits = Limits::from_env()?;
        let mut key: reqwest::header::HeaderValue =
            key.trim().parse().map_err(|_| MarketError::Schema)?;
        if key.is_empty() {
            return Err(MarketError::Schema);
        }
        key.set_sensitive(true);
        Ok(Self {
            http: secure_client().map_err(|_| MarketError::Transport)?,
            #[cfg(test)]
            test_origin: None,
            key,
            db,
            entitlement: None,
            auth_recheck_after: None,
            limits,
        })
    }

    #[cfg(test)]
    pub(crate) fn use_loopback(&mut self, address: std::net::SocketAddr) {
        assert!(address.ip().is_loopback());
        self.test_origin = Some(format!("http://{address}"));
        self.http = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
    }

    pub async fn refresh_entitlement(&mut self) -> Result<(), MarketError> {
        let checked = Utc::now();
        let raw = self.get("/key", &[], RequestKind::Entitlement).await?;
        let q: Quota = serde_json::from_value(raw).map_err(|_| MarketError::Schema)?;
        let all = [
            q.rate_limit_request_per_minute,
            q.monthly_call_credit,
            q.current_remaining_monthly_calls,
            q.api_key_rate_limit_request_per_minute,
            q.api_key_monthly_call_credit,
            q.api_key_current_total_monthly_calls,
        ];
        if all.iter().any(|value| *value < 0) {
            return Err(MarketError::Schema);
        }
        let rpm = q
            .rate_limit_request_per_minute
            .min(q.api_key_rate_limit_request_per_minute)
            .min(self.limits.rpm);
        let left = q
            .current_remaining_monthly_calls
            .saturating_sub(self.limits.reserve(q.monthly_call_credit))
            .min(
                q.api_key_monthly_call_credit
                    .saturating_sub(q.api_key_current_total_monthly_calls)
                    .saturating_sub(self.limits.reserve(q.api_key_monthly_call_credit)),
            );
        if left <= 0 {
            return Err(MarketError::Blocked(CoinGeckoBlock::MonthlyCreditReserve));
        }
        if rpm <= 0 {
            return Err(MarketError::Blocked(CoinGeckoBlock::RollingMinute));
        }
        self.entitlement = Some(Entitlement {
            rpm,
            remaining: left,
            checked,
        });
        self.auth_recheck_after = None;
        Ok(())
    }

    async fn quota_transaction(
        &self,
    ) -> Result<sqlx::Transaction<'_, sqlx::Postgres>, MarketError> {
        let mut tx = self.db.begin().await.map_err(|_| MarketError::Storage)?;
        sqlx::query("SELECT set_config('statement_timeout','5000',true), set_config('lock_timeout','1000',true), set_config('idle_in_transaction_session_timeout','10000',true)")
            .execute(&mut *tx).await.map_err(|_|MarketError::Storage)?;
        Ok(tx)
    }
    async fn reserve(&self, kind: RequestKind) -> Result<Uuid, MarketError> {
        tokio::time::timeout(Duration::from_secs(5), self.reserve_bounded(kind))
            .await
            .map_err(|_| MarketError::Storage)?
    }
    async fn reserve_bounded(&self, kind: RequestKind) -> Result<Uuid, MarketError> {
        let checked = self
            .entitlement
            .map_or_else(Utc::now, |grant| grant.checked);
        let mut tx = self.quota_transaction().await?;
        sqlx::query("SELECT pg_advisory_xact_lock(55108,3)")
            .execute(&mut *tx)
            .await
            .map_err(|_| MarketError::Storage)?;
        let attempted_at: chrono::DateTime<Utc> = sqlx::query_scalar("SELECT clock_timestamp()")
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| MarketError::Storage)?;
        let cooling_down: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM provider_cooldowns
            WHERE provider='coingecko' AND not_before>clock_timestamp())",
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| MarketError::Storage)?;
        if cooling_down {
            return Err(MarketError::Blocked(CoinGeckoBlock::ProviderCooldown));
        }
        let (rolling_minute,day_total,history_today,since_entitlement)=sqlx::query_as(
          "SELECT count(*) FILTER(WHERE attempted_at>$2-interval '1 minute'),
           count(*) FILTER(WHERE (attempted_at AT TIME ZONE 'UTC')::date=($2 AT TIME ZONE 'UTC')::date),
           count(*) FILTER(WHERE (attempted_at AT TIME ZONE 'UTC')::date=($2 AT TIME ZONE 'UTC')::date AND kind='history'),
           count(*) FILTER(WHERE attempted_at>=$1 AND kind<>'entitlement')
           FROM quota_attempts WHERE provider='coingecko'
           AND attempted_at>=LEAST($1,date_trunc('day',$2,'UTC'),$2-interval '1 minute')"
        ).bind(checked).bind(attempted_at).fetch_one(&mut *tx).await.map_err(|_|MarketError::Storage)?;
        let usage = RequestUsage {
            rolling_minute,
            day_total,
            history_today,
            since_entitlement,
        };
        if let Some(reason) = usage.blocked_by(kind, &self.limits, self.entitlement) {
            return Err(MarketError::Blocked(reason));
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO quota_attempts(id,provider,attempted_at,kind) VALUES($1,'coingecko',$3,$2)")
            .bind(id).bind(kind.name()).bind(attempted_at).execute(&mut *tx).await.map_err(|_|MarketError::Storage)?;
        sqlx::query("INSERT INTO quota_usage(date,provider,attempts) VALUES(($1 AT TIME ZONE 'UTC')::date,'coingecko',1)
            ON CONFLICT(date,provider) DO UPDATE SET attempts=quota_usage.attempts+1,updated_at=now()")
            .bind(attempted_at).execute(&mut *tx).await.map_err(|_|MarketError::Storage)?;
        tx.commit().await.map_err(|_| MarketError::Storage)?;
        Ok(id)
    }

    async fn settle(&self, id: Uuid, status: Option<StatusCode>) -> Result<(), MarketError> {
        tokio::time::timeout(Duration::from_secs(5), self.settle_bounded(id, status))
            .await
            .map_err(|_| MarketError::Storage)?
    }
    async fn settle_bounded(
        &self,
        id: Uuid,
        status: Option<StatusCode>,
    ) -> Result<(), MarketError> {
        let mut tx = self.quota_transaction().await?;
        sqlx::query("WITH updated AS (UPDATE quota_attempts SET status=$2,settled_at=now() WHERE id=$1 AND settled_at IS NULL
            RETURNING (attempted_at AT TIME ZONE 'UTC')::date AS day,kind)
            UPDATE quota_usage q SET successes=q.successes+1,
              estimated_credits=q.estimated_credits+CASE WHEN u.kind='entitlement' THEN 0 ELSE 1 END,updated_at=now()
            FROM updated u WHERE q.date=u.day AND q.provider='coingecko' AND $2 BETWEEN 200 AND 299")
            .bind(id).bind(status.map(|s|i32::from(s.as_u16()))).execute(&mut *tx).await.map_err(|_|MarketError::Storage)?;
        tx.commit().await.map_err(|_| MarketError::Storage)?;
        Ok(())
    }

    async fn defer_requests(&self, delay: Duration) -> Result<(), MarketError> {
        tokio::time::timeout(Duration::from_secs(5), self.defer_bounded(delay))
            .await
            .map_err(|_| MarketError::Storage)?
    }
    async fn defer_bounded(&self, delay: Duration) -> Result<(), MarketError> {
        let mut tx = self.quota_transaction().await?;
        sqlx::query("SELECT pg_advisory_xact_lock(55108,3)")
            .execute(&mut *tx)
            .await
            .map_err(|_| MarketError::Storage)?;
        let not_before = chrono::Duration::from_std(delay)
            .ok()
            .and_then(|delay| Utc::now().checked_add_signed(delay));
        sqlx::query("INSERT INTO provider_cooldowns(provider,not_before)
            VALUES('coingecko',coalesce($1,'infinity'::timestamptz))
            ON CONFLICT(provider) DO UPDATE SET not_before=greatest(provider_cooldowns.not_before,excluded.not_before)")
            .bind(not_before).execute(&mut *tx).await.map_err(|_|MarketError::Storage)?;
        tx.commit().await.map_err(|_| MarketError::Storage)?;
        Ok(())
    }

    async fn get(
        &mut self,
        path: &str,
        query: &[(&str, &str)],
        kind: RequestKind,
    ) -> Result<Value, MarketError> {
        let rechecking = match self.auth_recheck_after {
            None => false,
            Some(deadline)
                if matches!(kind, RequestKind::Entitlement) && Instant::now() >= deadline =>
            {
                true
            }
            Some(_) => return Err(MarketError::Circuit),
        };
        let origin = PRO;
        #[cfg(test)]
        let origin = self.test_origin.as_deref().unwrap_or(origin);
        for attempt in 0..3 {
            let id = self.reserve(kind).await?;
            if rechecking {
                self.auth_recheck_after = Some(Instant::now() + AUTH_RECHECK_DELAY);
            }
            let response = self
                .http
                .get(format!("{origin}{path}"))
                .header("x-cg-pro-api-key", self.key.clone())
                .query(query)
                .send()
                .await;
            let status = response.as_ref().ok().map(reqwest::Response::status);
            if matches!(
                status,
                Some(StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN)
            ) {
                self.auth_recheck_after = Some(Instant::now() + AUTH_RECHECK_DELAY);
            }
            self.settle(id, status).await?;
            let pause =
                Duration::from_millis(250 * (1 << attempt) + u64::from(id.as_bytes()[0] % 100));
            let retry_after = response
                .as_ref()
                .ok()
                .and_then(|reply| reply.headers().get("retry-after"))
                .and_then(|header| header.to_str().ok())
                .map_or(Duration::ZERO, |value| retry_hint(value, Utc::now()));
            if status == Some(StatusCode::TOO_MANY_REQUESTS) {
                self.defer_requests(retry_after.max(pause)).await?;
            }
            match retry_action(status, !rechecking && attempt < 2, pause, retry_after) {
                Ok(None) => {
                    return crate::bounded_json::read(
                        response.map_err(|_| MarketError::Transport)?,
                        crate::bounded_json::MARKET_BYTES,
                    )
                    .await
                    .map_err(|_| MarketError::Schema);
                }
                Ok(Some(delay)) => tokio::time::sleep(delay).await,
                Err(error) => return Err(error),
            }
        }
        Err(MarketError::Transport)
    }

    pub(crate) async fn discover(&mut self, query: Option<&str>) -> Result<Value, MarketError> {
        if let Some(query) = query {
            self.get(
                "/onchain/search/pools",
                &[
                    ("network", "solana"),
                    ("query", query),
                    ("include", "base_token,quote_token,dex"),
                    ("page", "1"),
                ],
                RequestKind::History,
            )
            .await
        } else {
            self.get(
                &format!("{SOLANA}/trending_pools"),
                &[
                    ("include", "base_token,quote_token,dex"),
                    ("page", "1"),
                    ("duration", "24h"),
                ],
                RequestKind::History,
            )
            .await
        }
    }
    pub(crate) async fn token_pools(&mut self, mint: &str) -> Result<Value, MarketError> {
        if !is_solana_address(mint) {
            return Err(MarketError::Schema);
        }
        self.get(
            &format!("{SOLANA}/tokens/{mint}/pools"),
            &[
                ("include", "base_token,quote_token,dex"),
                ("page", "1"),
                ("sort", "h24_volume_usd_liquidity_desc"),
                ("include_inactive_source", "false"),
            ],
            RequestKind::History,
        )
        .await
    }
    pub(crate) async fn mint_candles(
        &mut self,
        pool: &str,
        mint: &str,
        limit: u16,
        before: i64,
    ) -> Result<Value, MarketError> {
        if !is_solana_address(mint) {
            return Err(MarketError::Schema);
        }
        self.candle_request(pool, "hour", limit, before, mint, RequestKind::History)
            .await
    }
    async fn candle_request(
        &mut self,
        pool: &str,
        frame: &str,
        limit: u16,
        before: i64,
        token: &str,
        kind: RequestKind,
    ) -> Result<Value, MarketError> {
        if !is_solana_address(pool)
            || !matches!(frame, "hour" | "minute")
            || !(1..=168).contains(&limit)
        {
            return Err(MarketError::Schema);
        }
        self.get(
            &format!("{SOLANA}/pools/{pool}/ohlcv/{frame}"),
            &[
                ("limit", &limit.to_string()),
                ("before_timestamp", &before.to_string()),
                ("currency", "usd"),
                ("token", token),
                ("include_empty_intervals", "false"),
            ],
            kind,
        )
        .await
    }

    pub async fn trades(
        &mut self,
        pool: &str,
        range: Option<(&str, &str)>,
        cursor: Option<&str>,
    ) -> Result<Value, MarketError> {
        self.trade_request(pool, range, cursor, RequestKind::History)
            .await
    }

    async fn trade_request(
        &mut self,
        pool: &str,
        range: Option<(&str, &str)>,
        cursor: Option<&str>,
        kind: RequestKind,
    ) -> Result<Value, MarketError> {
        if !is_solana_address(pool) || cursor.is_some_and(|cursor| cursor.len() > 2048) {
            return Err(MarketError::Schema);
        }
        let mut query = vec![("per_page", "100"), ("include_anomalous", "false")];
        if let Some((from, to)) = range {
            query.extend([("from", from), ("to", to)]);
        }
        if let Some(cursor) = cursor {
            query.push(("cursor", cursor));
        }
        self.get(
            &format!(
                "{SOLANA}/pools/{pool}/trades{}",
                if range.is_some() { "/range" } else { "" }
            ),
            &query,
            kind,
        )
        .await
    }
}
fn retry_action(
    status: Option<StatusCode>,
    may_retry: bool,
    pause: Duration,
    retry_after: Duration,
) -> Result<Option<Duration>, MarketError> {
    match status {
        Some(code) if code.is_success() => Ok(None),
        Some(StatusCode::TOO_MANY_REQUESTS)
            if may_retry && retry_after <= Duration::from_secs(10) =>
        {
            Ok(Some(retry_after.max(pause)))
        }
        Some(StatusCode::TOO_MANY_REQUESTS) => {
            Err(MarketError::Blocked(CoinGeckoBlock::Upstream429))
        }
        Some(code) if code.is_server_error() && may_retry => Ok(Some(pause)),
        Some(code) => Err(MarketError::Http(code.as_u16())),
        None if may_retry => Ok(Some(pause)),
        None => Err(MarketError::Transport),
    }
}

pub fn decimal(value: &Value) -> Option<String> {
    let value = value.as_str()?;
    let (integer, fraction) = value.split_once('.').unwrap_or((value, ""));
    (value.len() <= 128
        && !integer.is_empty()
        && !(integer.len() > 1 && integer.starts_with('0'))
        && !value.ends_with('.')
        && integer
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit()))
    .then(|| value.to_string())
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod operational_tests;
