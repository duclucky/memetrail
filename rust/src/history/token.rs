use super::*;
use serde_json::Value;

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TokenPool {
    pub address: String,
    pub venue: Option<String>,
    pub base_mint: String,
    pub quote_mint: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Catalog {
    pub mint: String,
    pub symbol: Option<String>,
    pub markets: Vec<TokenPool>,
    pub fetched_at: i64,
    pub pages_examined: usize,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct TokenQuery {
    pub mint: Option<String>,
    #[serde(default, deserialize_with = "optional_pool")]
    pub pool: Option<String>,
    pub end_utc: Option<String>,
    pub hours: Option<u8>,
    pub network: Option<String>,
}
fn optional_pool<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(Option::<String>::deserialize(d)?.filter(|s| !s.is_empty()))
}
impl TokenQuery {
    pub(crate) fn validate(&self, now: i64) -> Result<HistoryQuery, Fault> {
        if self.network.as_deref().is_some_and(|n| n != NETWORK) {
            return Err(Fault::Network);
        }
        let mint = self
            .mint
            .as_deref()
            .filter(|m| is_solana_address(m))
            .ok_or(Fault::Input)?;
        let query = HistoryQuery {
            pool: self.pool.clone().unwrap_or_else(|| mint.into()),
            end_utc: self.end_utc.clone(),
            hours: Some(self.hours.unwrap_or(24)),
            network: Some(NETWORK.into()),
        };
        query.validate(now)?;
        Ok(query)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TokenWindow {
    pub history: HistoricalWindow,
    pub catalog: Catalog,
}
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Key {
    pub(super) mint: String,
    pub(super) pool: Option<String>,
    pub(super) start: i64,
    pub(super) end: i64,
}
pub(super) struct Entry {
    key: Key,
    loaded: Instant,
    result: Result<TokenWindow, Fault>,
}

pub(super) fn token_id(value: &Value) -> Result<String, Fault> {
    if value["type"] != "token" {
        return Err(Fault::Source);
    }
    value["id"]
        .as_str()
        .and_then(|v| v.strip_prefix("solana_"))
        .filter(|m| is_solana_address(m))
        .map(str::to_owned)
        .ok_or(Fault::Source)
}
pub(crate) fn parse_catalog(raw: &Value, mint: &str, now: i64) -> Result<Catalog, Fault> {
    if !is_solana_address(mint) {
        return Err(Fault::Input);
    }
    let rows = raw["data"]
        .as_array()
        .filter(|r| r.len() <= 20)
        .ok_or(Fault::Source)?;
    let mut markets = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for row in rows {
        let address = row["attributes"]["address"]
            .as_str()
            .filter(|a| is_solana_address(a))
            .ok_or(Fault::Source)?;
        if row["type"] != "pool"
            || row["id"] != format!("solana_{address}")
            || !seen.insert(address)
        {
            return Err(Fault::Source);
        }
        if let Some(network) = row.pointer("/relationships/network/data")
            && (network["id"] != "solana" || network["type"] != "network")
        {
            return Err(Fault::Source);
        }
        let base = token_id(&row["relationships"]["base_token"]["data"])?;
        let quote = token_id(&row["relationships"]["quote_token"]["data"])?;
        if base == quote || mint != base && mint != quote {
            return Err(Fault::Source);
        }
        let venue = row
            .pointer("/relationships/dex/data/id")
            .and_then(Value::as_str)
            .filter(|d| {
                !d.is_empty()
                    && d.len() <= 64
                    && d.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
            })
            .map(str::to_owned);
        markets.push(TokenPool {
            address: address.into(),
            venue,
            base_mint: base,
            quote_mint: quote,
        });
    }
    let mut symbol = None;
    if let Some(included) = raw.get("included") {
        let included = included
            .as_array()
            .filter(|r| r.len() <= 61)
            .ok_or(Fault::Source)?;
        for row in included.iter().filter(|r| r["type"] == "token") {
            let address = token_id(row)?;
            if row["attributes"]["address"] != address {
                return Err(Fault::Source);
            }
            if address == mint {
                symbol = row["attributes"]["symbol"]
                    .as_str()
                    .filter(|s| {
                        !s.is_empty() && s.chars().count() <= 40 && !s.chars().any(char::is_control)
                    })
                    .map(str::to_owned);
            }
        }
    }
    Ok(Catalog {
        mint: mint.into(),
        symbol,
        markets,
        fetched_at: now,
        pages_examined: 1,
    })
}

async fn cache(reader: &Reader, key: &Key) -> Option<Result<TokenWindow, Fault>> {
    let mut entries = reader.token_cache.lock().await;
    entries.retain(|e| e.loaded.elapsed() < CACHE_TTL);
    entries
        .iter()
        .find(|e| {
            e.key.mint == key.mint
                && e.key.start == key.start
                && e.key.end == key.end
                && (e.key.pool == key.pool
                    || e.result.as_ref().is_ok_and(|w| {
                        key.pool.as_deref().map_or_else(
                            || {
                                w.catalog
                                    .markets
                                    .first()
                                    .is_some_and(|p| p.address == w.history.replay.pool)
                            },
                            |pool| pool == w.history.replay.pool,
                        )
                    }))
        })
        .map(|e| e.result.clone())
}
pub(super) async fn remember(reader: &Reader, key: Key, result: Result<TokenWindow, Fault>) {
    if result.is_err() && !matches!(result, Err(Fault::UnknownMint | Fault::UnlistedPool)) {
        return;
    }
    let mut entries = reader.token_cache.lock().await;
    if entries.len() >= CACHE_CAPACITY {
        entries.pop_front();
    }
    entries.push_back(Entry {
        key,
        loaded: Instant::now(),
        result,
    });
}
pub(super) async fn serve(
    State(reader): State<Arc<Reader>>,
    Query(query): Query<TokenQuery>,
) -> Result<Json<TokenWindow>, Fault> {
    let exact = query.validate(Utc::now().timestamp())?;
    let mut window = exact.validate(Utc::now().timestamp())?;
    let mint = query.mint.as_deref().ok_or(Fault::Input)?;
    let key = Key {
        mint: mint.into(),
        pool: query.pool.clone(),
        start: window.start,
        end: window.end,
    };
    if let Some(result) = cache(&reader, &key).await {
        return result.map(Json);
    }
    let mut market = crate::admission::lock(&reader.market, &reader.pending)
        .await
        .map_err(|_| Fault::Busy)?;
    if let Some(result) = cache(&reader, &key).await {
        return result.map(Json);
    }
    market.check_entitlement().await?;
    let result = async {
        let catalog = {
            let mut entries = reader.token_cache.lock().await;
            entries.retain(|e| e.loaded.elapsed() < CACHE_TTL);
            entries.iter().filter(|e| e.key.mint == mint).find_map(|e| {
                e.result
                    .as_ref()
                    .ok()
                    .filter(|w| {
                        let age = Utc::now().timestamp() - w.catalog.fetched_at;
                        (0..=300).contains(&age)
                    })
                    .map(|w| w.catalog.clone())
            })
        };
        let catalog = if let Some(catalog) = catalog {
            catalog
        } else {
            let raw = match market.client.token_pools(mint).await {
                Ok(raw) => raw,
                Err(MarketError::Http(404)) => return Err(Fault::UnknownMint),
                Err(e) => return Err(e.into()),
            };
            parse_catalog(&raw, mint, Utc::now().timestamp())?
        };
        if catalog.markets.is_empty() {
            return Err(Fault::UnknownMint);
        }
        let selected = if let Some(pool) = &query.pool {
            catalog.markets.iter().find(|m| &m.address == pool)
        } else {
            catalog.markets.first()
        }
        .ok_or(Fault::UnlistedPool)?;
        window.pool = selected.address.clone();
        let history = crate::replay::observe_mint_window(
            &mut market.client,
            &window,
            [&selected.base_mint, &selected.quote_mint],
            mint,
        )
        .await?;
        Ok(TokenWindow { history, catalog })
    }
    .await;
    remember(&reader, key, result.clone()).await;
    result.map(Json)
}
impl Client {
    pub(crate) async fn token_window(&self, query: &TokenQuery) -> Result<TokenWindow, Fault> {
        let validated = query.validate(Utc::now().timestamp())?;
        let window = validated.validate(Utc::now().timestamp())?;
        let mut exact = query.clone();
        exact.end_utc = window.exact_query().end_utc;
        exact.hours = validated.hours;
        let response = self
            .http
            .get(format!("{}/token/window", self.origin))
            .query(&exact)
            .send()
            .await
            .map_err(|_| Fault::Source)?;
        if !response.status().is_success() {
            return Err(
                crate::bounded_json::read(response, crate::bounded_json::ERROR_BYTES)
                    .await
                    .unwrap_or(Fault::Source),
            );
        }
        let result: TokenWindow =
            crate::bounded_json::read(response, crate::bounded_json::READER_BYTES)
                .await
                .map_err(|_| Fault::Source)?;
        let mint = query.mint.as_deref().ok_or(Fault::Input)?;
        let history = &result.history;
        if history.replay.mode != Mode::Live
            || history.price_mint != mint
            || result.catalog.mint != mint
            || history.replay.starts_at != window.start
            || history.replay.ends_at != window.end
            || query
                .pool
                .as_ref()
                .is_some_and(|p| p != &history.replay.pool)
            || !result.catalog.markets.iter().any(|p| {
                p.address == history.replay.pool && (p.base_mint == mint || p.quote_mint == mint)
            })
        {
            return Err(Fault::Source);
        }
        Ok(result)
    }
}

pub(super) async fn cached_window(
    reader: &Reader,
    query: &TokenQuery,
) -> Option<Result<TokenWindow, Fault>> {
    let window = query
        .validate(Utc::now().timestamp())
        .ok()?
        .validate(Utc::now().timestamp())
        .ok()?;
    cache(
        reader,
        &Key {
            mint: query.mint.clone()?,
            pool: query.pool.clone(),
            start: window.start,
            end: window.end,
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn raw() -> Value {
        let mint = crate::domain::WSOL;
        let quote = crate::domain::USDC_MINT;
        let pool = crate::replay::PROBE_POOL;
        json!({"data":[{"type":"pool","id":format!("solana_{pool}"),
          "attributes":{"address":pool},
          "relationships":{"base_token":{"data":{"type":"token","id":format!("solana_{mint}")}},
            "quote_token":{"data":{"type":"token","id":format!("solana_{quote}")}},
            "dex":{"data":{"type":"dex","id":"synthetic-venue"}}}}],
          "included":[{"type":"token","id":format!("solana_{mint}"),"attributes":{"address":mint,"symbol":"SYNTHETIC"}}]})
    }
    #[tokio::test]
    async fn regression_share_lookup_reuses_implicit_pool_window() {
        let db = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://unit:unit@127.0.0.1/unit")
            .unwrap();
        let reader = Reader {
            verifier: None,
            db: db.clone(),
            market: tokio::sync::Mutex::new(Market {
                client: MarketClient::new("unit", db).unwrap(),
                checked: None,
            }),
            pending: tokio::sync::Semaphore::new(crate::admission::MAX_PENDING),
            token_cache: tokio::sync::Mutex::new(std::collections::VecDeque::new()),
            discovery_cache: tokio::sync::Mutex::new(std::collections::VecDeque::new()),
        };
        let mint = crate::domain::WSOL;
        let pool = crate::replay::PROBE_POOL;
        let mut history = HistoricalWindow {
            replay: crate::replay::Case {
                id: "unit".into(),
                mode: Mode::Live,
                title: "Synthetic cache regression".into(),
                pool: pool.into(),
                starts_at: 1800000000,
                ends_at: 1800003600,
                collected_at: 1800003600,
                candles: vec![],
                events: vec![],
                expected_buckets: 1,
                trades_bounded: true,
                source: None,
            },
            price_mint: mint.into(),
            trade_coverage: TradeCoverage::Unavailable,
            observation_hash: String::new(),
        };
        history.seal();
        let catalog = Catalog {
            mint: mint.into(),
            symbol: None,
            markets: vec![TokenPool {
                address: pool.into(),
                venue: None,
                base_mint: mint.into(),
                quote_mint: crate::domain::USDC_MINT.into(),
            }],
            fetched_at: 1800003600,
            pages_examined: 1,
        };
        remember(
            &reader,
            Key {
                mint: mint.into(),
                pool: None,
                start: 1800000000,
                end: 1800003600,
            },
            Ok(TokenWindow { history, catalog }),
        )
        .await;
        assert!(
            cache(
                &reader,
                &Key {
                    mint: mint.into(),
                    pool: Some(pool.into()),
                    start: 1800000000,
                    end: 1800003600
                }
            )
            .await
            .is_some(),
            "sharing the resolved pool must reuse the observed window"
        );
        assert!(
            cache(
                &reader,
                &Key {
                    mint: mint.into(),
                    pool: Some(crate::domain::USDC_MINT.into()),
                    start: 1800000000,
                    end: 1800003600
                }
            )
            .await
            .is_none(),
            "an unrelated pool must not hit that cache"
        );
    }
    #[test]
    fn token_catalog_is_not_limited_to_the_snapshot_database_or_base_side() {
        let v = raw();
        let base = parse_catalog(&v, crate::domain::WSOL, 1800000000).unwrap();
        assert_eq!(base.markets.len(), 1);
        assert_eq!(base.symbol.as_deref(), Some("SYNTHETIC"));
        let quote = parse_catalog(&v, crate::domain::USDC_MINT, 1800000000).unwrap();
        assert_eq!(quote.markets[0].quote_mint, crate::domain::USDC_MINT);
        assert_eq!(quote.pages_examined, 1);
        assert!(
            parse_catalog(&json!({"data":[]}), crate::domain::WSOL, 1800000000)
                .unwrap()
                .markets
                .is_empty()
        );
    }
    #[test]
    fn catalog_refuses_cross_network_unrelated_and_conflicting_pool_identity() {
        let mut v = raw();
        v["data"][0]["id"] = json!("eth_not-solana");
        assert!(parse_catalog(&v, crate::domain::WSOL, 1800000000).is_err());
        let mut v = raw();
        v["data"][0]["relationships"]["network"] = json!({"data":{"id":"eth","type":"network"}});
        assert!(parse_catalog(&v, crate::domain::WSOL, 1800000000).is_err());
        assert!(parse_catalog(&raw(), crate::replay::PROBE_POOL, 1800000000).is_err());
        let mut v = raw();
        v["included"][0]["attributes"]["address"] = json!(crate::domain::USDC_MINT);
        assert!(parse_catalog(&v, crate::domain::WSOL, 1800000000).is_err());
    }
}

#[cfg(test)]
mod concurrency_regression {
    use super::*;
    #[tokio::test]
    async fn cold_waiter_rechecks_cache_after_an_inflight_load() {
        let reader = Arc::new(super::super::synthetic_cached_reader());
        let end = Utc::now().timestamp().div_euclid(3600) * 3600;
        let mint = crate::domain::WSOL.to_owned();
        let pool = crate::replay::PROBE_POOL.to_owned();
        let query = TokenQuery {
            mint: Some(mint.clone()),
            pool: Some(pool.clone()),
            end_utc: DateTime::from_timestamp(end, 0)
                .map(|t| t.format("%Y-%m-%dT%H:%M").to_string()),
            hours: Some(6),
            network: Some(NETWORK.into()),
        };
        let guard = reader.market.lock().await;
        let task = tokio::spawn(serve(State(reader.clone()), Query(query)));
        tokio::time::sleep(Duration::from_millis(25)).await;
        let mut history = HistoricalWindow {
            replay: crate::replay::Case {
                id: "synthetic".into(),
                mode: Mode::Live,
                title: "Synthetic concurrency regression".into(),
                pool: pool.clone(),
                starts_at: end - 21600,
                ends_at: end,
                collected_at: end,
                candles: vec![],
                events: vec![],
                expected_buckets: 6,
                trades_bounded: true,
                source: None,
            },
            price_mint: mint.clone(),
            trade_coverage: TradeCoverage::Unavailable,
            observation_hash: String::new(),
        };
        history.seal();
        remember(
            &reader,
            Key {
                mint: mint.clone(),
                pool: Some(pool.clone()),
                start: end - 21600,
                end,
            },
            Ok(TokenWindow {
                history,
                catalog: Catalog {
                    mint,
                    symbol: None,
                    markets: vec![TokenPool {
                        address: pool,
                        venue: None,
                        base_mint: crate::domain::WSOL.into(),
                        quote_mint: crate::domain::USDC_MINT.into(),
                    }],
                    fetched_at: end,
                    pages_examined: 1,
                },
            }),
        )
        .await;
        drop(guard);
        assert!(
            tokio::time::timeout(Duration::from_millis(300), task)
                .await
                .unwrap()
                .unwrap()
                .is_ok(),
            "a concurrent cold request must wait and reuse the just-loaded window"
        );
    }
}
