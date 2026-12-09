use super::*;
use token::{TokenQuery, TokenWindow};
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompareQuery {
    pub mint: Option<String>,
    pub pool_a: Option<String>,
    pub pool_b: Option<String>,
    pub pool_c: Option<String>,
    pub end_utc: Option<String>,
    pub hours: Option<u8>,
    pub network: Option<String>,
}
impl CompareQuery {
    pub(crate) fn queries(&self, now: i64) -> Result<Vec<TokenQuery>, Fault> {
        if self.network.as_deref().is_some_and(|n| n != NETWORK) {
            return Err(Fault::Network);
        }
        let mint = self
            .mint
            .as_ref()
            .filter(|m| is_solana_address(m))
            .ok_or(Fault::Input)?;
        let a = self
            .pool_a
            .as_ref()
            .filter(|p| is_solana_address(p))
            .ok_or(Fault::Input)?;
        let b = self
            .pool_b
            .as_ref()
            .filter(|p| is_solana_address(p))
            .ok_or(Fault::Input)?;
        let mut pools = vec![a, b];
        if let Some(c) = self.pool_c.as_ref().filter(|c| !c.is_empty()) {
            if !is_solana_address(c) {
                return Err(Fault::Input);
            }
            pools.push(c);
        }
        let mut seen = std::collections::HashSet::new();
        if !pools.iter().all(|p| seen.insert(*p)) {
            return Err(Fault::Input);
        }
        let mut out = vec![];
        for pool in pools {
            let mut q = TokenQuery {
                mint: Some(mint.clone()),
                pool: Some(pool.clone()),
                end_utc: self.end_utc.clone(),
                hours: self.hours,
                network: Some(NETWORK.into()),
            };
            let window = q.validate(now)?.validate(now)?;
            q.end_utc = window.exact_query().end_utc;
            q.hours = Some(((window.end - window.start) / crate::replay::HOUR) as u8);
            out.push(q);
        }
        Ok(out)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PoolOutcome {
    pub pool: String,
    pub window: Option<TokenWindow>,
    pub error: Option<Fault>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PoolComparison {
    pub mint: String,
    pub starts_at: i64,
    pub ends_at: i64,
    pub outcomes: Vec<PoolOutcome>,
}
pub(super) async fn serve(
    State(reader): State<Arc<Reader>>,
    Query(query): Query<CompareQuery>,
) -> Result<Json<PoolComparison>, Fault> {
    let queries = query.queries(Utc::now().timestamp())?;
    let window = queries[0]
        .validate(Utc::now().timestamp())?
        .validate(Utc::now().timestamp())?;
    let mut outcomes = vec![];
    for q in queries {
        let pool = q.pool.clone().ok_or(Fault::Input)?;
        match token::serve(State(reader.clone()), Query(q)).await {
            Ok(Json(window)) => outcomes.push(PoolOutcome {
                pool,
                window: Some(window),
                error: None,
            }),
            Err(error) => outcomes.push(PoolOutcome {
                pool,
                window: None,
                error: Some(error),
            }),
        }
    }
    Ok(Json(PoolComparison {
        mint: query.mint.ok_or(Fault::Input)?,
        starts_at: window.start,
        ends_at: window.end,
        outcomes,
    }))
}
impl Client {
    pub(crate) async fn compare(&self, query: &CompareQuery) -> Result<PoolComparison, Fault> {
        let now = Utc::now().timestamp();
        let qs = query.queries(now)?;
        let exact = qs[0].validate(now)?.validate(now)?;
        let mut canonical = query.clone();
        canonical.end_utc = qs[0].end_utc.clone();
        canonical.hours = qs[0].hours;
        let r = self
            .http
            .get(format!("{}/token/compare", self.origin))
            .query(&canonical)
            .send()
            .await
            .map_err(|_| Fault::Source)?;
        if !r.status().is_success() {
            return Err(
                crate::bounded_json::read(r, crate::bounded_json::ERROR_BYTES)
                    .await
                    .unwrap_or(Fault::Source),
            );
        }
        let data: PoolComparison = crate::bounded_json::read(r, crate::bounded_json::READER_BYTES)
            .await
            .map_err(|_| Fault::Source)?;
        if data.mint != query.mint.as_deref().unwrap_or_default()
            || data.starts_at != exact.start
            || data.ends_at != exact.end
            || data.outcomes.len() != qs.len()
        {
            return Err(Fault::Source);
        }
        for (row, q) in data.outcomes.iter().zip(&qs) {
            if Some(&row.pool) != q.pool.as_ref() || row.window.is_some() == row.error.is_some() {
                return Err(Fault::Source);
            }
            if let Some(w) = &row.window
                && (w.history.price_mint != data.mint
                    || w.catalog.mint != data.mint
                    || w.history.replay.pool != row.pool
                    || w.history.replay.mode != Mode::Live
                    || w.history.replay.starts_at != exact.start
                    || w.history.replay.ends_at != exact.end
                    || !w.catalog.markets.iter().any(|p| {
                        p.address == row.pool
                            && (p.base_mint == data.mint || p.quote_mint == data.mint)
                    }))
            {
                return Err(Fault::Source);
            }
        }
        Ok(data)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pool_set_is_bounded_unique_and_solana_only() {
        let mut q = CompareQuery {
            mint: Some(crate::domain::WSOL.into()),
            pool_a: Some(crate::domain::WSOL.into()),
            pool_b: Some(crate::domain::USDC_MINT.into()),
            end_utc: Some("2026-12-08T01:00".into()),
            hours: Some(6),
            network: Some("solana".into()),
            ..Default::default()
        };
        assert_eq!(q.queries(1800000000).unwrap().len(), 2);
        q.pool_c = q.pool_a.clone();
        assert!(q.queries(1800000000).is_err());
        q.pool_c = None;
        q.network = Some("eth".into());
        assert_eq!(q.queries(1800000000).unwrap_err(), Fault::Network);
    }
}

#[cfg(test)]
mod partial_tests {
    use super::*;
    #[tokio::test]
    async fn one_unlisted_pool_does_not_erase_available_reports() {
        let reader = Arc::new(super::super::synthetic_cached_reader());
        let end = (Utc::now().timestamp() / crate::replay::HOUR) * crate::replay::HOUR;
        let a = crate::domain::USDC_MINT.to_owned();
        let b = crate::domain::WSOL.to_owned();
        let missing = crate::replay::PROBE_POOL.to_owned();
        let catalog = token::Catalog {
            mint: crate::domain::WSOL.into(),
            symbol: Some("SYNTHETIC".into()),
            markets: vec![a.clone(), b.clone()]
                .into_iter()
                .map(|address| token::TokenPool {
                    address,
                    venue: None,
                    base_mint: crate::domain::WSOL.into(),
                    quote_mint: crate::domain::USDC_MINT.into(),
                })
                .collect(),
            fetched_at: Utc::now().timestamp(),
            pages_examined: 1,
        };
        for pool in [&a, &b] {
            let mut history = HistoricalWindow {
                replay: crate::replay::Case {
                    id: "unit".into(),
                    mode: Mode::Live,
                    title: "Synthetic cached comparison".into(),
                    pool: pool.clone(),
                    starts_at: end - 6 * crate::replay::HOUR,
                    ends_at: end,
                    collected_at: end,
                    candles: vec![],
                    events: vec![],
                    expected_buckets: 6,
                    trades_bounded: true,
                    source: None,
                },
                price_mint: crate::domain::WSOL.into(),
                trade_coverage: TradeCoverage::Unavailable,
                observation_hash: String::new(),
            };
            history.seal();
            token::remember(
                &reader,
                token::Key {
                    mint: crate::domain::WSOL.into(),
                    pool: Some(pool.clone()),
                    start: end - 6 * crate::replay::HOUR,
                    end,
                },
                Ok(token::TokenWindow {
                    history,
                    catalog: catalog.clone(),
                }),
            )
            .await;
        }
        let q = CompareQuery {
            mint: Some(crate::domain::WSOL.into()),
            pool_a: Some(a),
            pool_b: Some(b),
            pool_c: Some(missing),
            end_utc: DateTime::from_timestamp(end, 0)
                .map(|t| t.format("%Y-%m-%dT%H:%M").to_string()),
            hours: Some(6),
            network: Some("solana".into()),
        };
        let result =
            tokio::time::timeout(Duration::from_millis(200), serve(State(reader), Query(q)))
                .await
                .unwrap()
                .unwrap()
                .0;
        assert_eq!(
            result
                .outcomes
                .iter()
                .filter(|r| r.window.is_some())
                .count(),
            2
        );
        assert_eq!(result.outcomes[2].error, Some(Fault::UnlistedPool));
    }
}

#[cfg(test)]
mod stability_regressions {
    use super::*;
    fn query() -> CompareQuery {
        CompareQuery {
            mint: Some(crate::domain::WSOL.into()),
            pool_a: Some(crate::domain::WSOL.into()),
            pool_b: Some(crate::domain::USDC_MINT.into()),
            hours: Some(6),
            network: Some("solana".into()),
            ..Default::default()
        }
    }
    #[test]
    fn stability_compare_freezes_default_window_across_hour_rollover() {
        let before = 1800000000 + 3599;
        let rows = query().queries(before).unwrap();
        let original = rows[0].validate(before).unwrap().validate(before).unwrap();
        for row in rows {
            assert!(row.end_utc.is_some(), "window must be pinned before IO");
            let later = row
                .validate(before + 2)
                .unwrap()
                .validate(before + 2)
                .unwrap();
            assert_eq!((original.start, original.end), (later.start, later.end));
        }
    }
    #[tokio::test]
    async fn stability_compare_sends_canonical_window_to_reader() {
        let captured = Arc::new(Mutex::new(None::<CompareQuery>));
        let c = captured.clone();
        let router = Router::new().route(
            "/token/compare",
            get(move |Query(q): Query<CompareQuery>| {
                let c = c.clone();
                async move {
                    let now = Utc::now().timestamp();
                    let rows = q.queries(now).unwrap();
                    let w = rows[0].validate(now).unwrap().validate(now).unwrap();
                    *c.lock().await = Some(q.clone());
                    Json(PoolComparison {
                        mint: q.mint.unwrap(),
                        starts_at: w.start,
                        ends_at: w.end,
                        outcomes: rows
                            .into_iter()
                            .map(|q| PoolOutcome {
                                pool: q.pool.unwrap(),
                                window: None,
                                error: Some(Fault::Source),
                            })
                            .collect(),
                    })
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let client = Client {
            http: reqwest::Client::new(),
            origin: format!("http://{address}"),
        };
        let result = client.compare(&query()).await;
        task.abort();
        assert!(result.is_ok());
        assert!(
            captured.lock().await.as_ref().unwrap().end_utc.is_some(),
            "reader request must not recompute current hour"
        );
    }
}
