// Solana-only, bounded discovery. Metadata is provider-supplied, not a safety label.
use super::*;
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct DiscoveryQuery {
    pub query: Option<String>,
    pub network: Option<String>,
}
impl DiscoveryQuery {
    pub(crate) fn normalized(&self) -> Result<Self, Fault> {
        if self.network.as_deref().is_some_and(|s| s != NETWORK) {
            return Err(Fault::Network);
        }
        let query = self
            .query
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        if query.as_ref().is_some_and(|s| {
            !(2..=64).contains(&s.chars().count())
                || s.len() > 160
                || s.chars()
                    .any(|c| c.is_control() || matches!(c, ':' | '/' | '\\' | '<' | '>'))
        }) {
            return Err(Fault::Input);
        }
        Ok(Self {
            query,
            network: Some(NETWORK.into()),
        })
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FoundPool {
    pub address: String,
    pub venue: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FoundToken {
    pub mint: String,
    pub name: Option<String>,
    pub symbol: Option<String>,
    pub pools: Vec<FoundPool>,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Discovery {
    pub schema_version: String,
    pub network: String,
    pub mode: Mode,
    pub query: Option<String>,
    pub kind: String,
    pub fetched_at: i64,
    pub pools_returned: usize,
    pub pages_examined: usize,
    pub items: Vec<FoundToken>,
    pub scope: String,
}
pub(super) struct Cached {
    query: Option<String>,
    loaded: Instant,
    result: Discovery,
}
fn text(v: &Value, max: usize) -> Option<String> {
    v.as_str()
        .filter(|s| !s.is_empty() && s.chars().count() <= max && !s.chars().any(char::is_control))
        .map(str::to_owned)
}
pub(crate) fn parse(raw: &Value, q: &DiscoveryQuery, now: i64) -> Result<Discovery, Fault> {
    let q = q.normalized()?;
    let rows = raw["data"]
        .as_array()
        .filter(|a| a.len() <= 20)
        .ok_or(Fault::Source)?;
    let included = raw["included"].as_array();
    if included.is_some_and(|a| a.len() > 61) {
        return Err(Fault::Source);
    }
    let mut metadata = BTreeMap::new();
    for r in included
        .into_iter()
        .flatten()
        .filter(|r| r["type"] == "token")
    {
        let mint = super::token::token_id(r)?;
        if r["attributes"]["address"] != mint || metadata.contains_key(&mint) {
            return Err(Fault::Source);
        }
        metadata.insert(
            mint,
            (
                text(&r["attributes"]["name"], 120),
                text(&r["attributes"]["symbol"], 40),
            ),
        );
    }
    let mut items: Vec<FoundToken> = Vec::new();
    let mut seen = HashSet::new();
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
        if let Some(n) = row.pointer("/relationships/network/data")
            && (n["id"] != "solana" || n["type"] != "network")
        {
            return Err(Fault::Source);
        }
        let base = super::token::token_id(&row["relationships"]["base_token"]["data"])?;
        let quote = super::token::token_id(&row["relationships"]["quote_token"]["data"])?;
        if base == quote {
            return Err(Fault::Source);
        }
        let venue = text(&row["relationships"]["dex"]["data"]["id"], 64).filter(|s| {
            s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        });
        let candidates = if let Some(query) = q.query.as_ref() {
            let needle = query.to_lowercase();
            let matched: Vec<_> = [&base, &quote]
                .into_iter()
                .filter(|mint| {
                    *mint == query
                        || metadata.get(*mint).is_some_and(|(name, symbol)| {
                            [name, symbol].iter().any(|v| {
                                v.as_ref()
                                    .is_some_and(|s| s.to_lowercase().contains(&needle))
                            })
                        })
                })
                .cloned()
                .collect();
            if matched.is_empty() {
                vec![base, quote]
            } else {
                matched
            }
        } else {
            vec![base]
        };
        for mint in candidates {
            let (name, symbol) = metadata.get(&mint).cloned().unwrap_or_default();
            if let Some(item) = items.iter_mut().find(|i| i.mint == mint) {
                item.pools.push(FoundPool {
                    address: address.into(),
                    venue: venue.clone(),
                });
            } else {
                items.push(FoundToken {
                    mint,
                    name,
                    symbol,
                    pools: vec![FoundPool {
                        address: address.into(),
                        venue: venue.clone(),
                    }],
                });
            }
        }
    }
    Ok(Discovery{schema_version:"solana-discovery/1".into(),network:NETWORK.into(),mode:Mode::Live,
 query:q.query.clone(),kind:if q.query.is_some(){"search"}else{"trending"}.into(),fetched_at:now,pools_returned:rows.len(),pages_examined:1,items,
 scope:"Tokens from the first page of up to 20 Solana pools returned by CoinGecko. Provider ranking and metadata are not a memecoin classification, safety rating or recommendation. Search matches may refer to a pool; inspect the mint.".into()})
}
async fn cached(reader: &Reader, q: &DiscoveryQuery) -> Option<Discovery> {
    let mut cache = reader.discovery_cache.lock().await;
    cache.retain(|e| e.loaded.elapsed() < Duration::from_secs(60));
    cache
        .iter()
        .find(|e| e.query == q.query)
        .map(|e| e.result.clone())
}
pub(super) async fn serve(
    State(reader): State<Arc<Reader>>,
    Query(q): Query<DiscoveryQuery>,
) -> Result<Json<Discovery>, Fault> {
    let q = q.normalized()?;
    if let Some(v) = cached(&reader, &q).await {
        return Ok(Json(v));
    }
    let mut market = crate::admission::lock(&reader.market, &reader.pending)
        .await
        .map_err(|_| Fault::Busy)?;
    if let Some(v) = cached(&reader, &q).await {
        return Ok(Json(v));
    }
    market.check_entitlement().await?;
    let raw = market.client.discover(q.query.as_deref()).await?;
    let result = parse(&raw, &q, Utc::now().timestamp())?;
    let mut cache = reader.discovery_cache.lock().await;
    if cache.len() >= 16 {
        cache.pop_front();
    }
    cache.push_back(Cached {
        query: q.query,
        loaded: Instant::now(),
        result: result.clone(),
    });
    Ok(Json(result))
}
impl Client {
    pub(crate) async fn discover(&self, q: &DiscoveryQuery) -> Result<Discovery, Fault> {
        let q = q.normalized()?;
        let response = self
            .http
            .get(format!("{}/token/discover", self.origin))
            .query(&q)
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
        let result: Discovery =
            crate::bounded_json::read(response, crate::bounded_json::READER_BYTES)
                .await
                .map_err(|_| Fault::Source)?;
        if result.query != q.query
            || result.network != NETWORK
            || result.mode != Mode::Live
            || result.schema_version != "solana-discovery/1"
            || result.pages_examined != 1
            || result.pools_returned > 20
            || result.items.len() > 40
            || result.items.iter().any(|i| {
                !is_solana_address(&i.mint)
                    || i.pools.is_empty()
                    || i.pools.len() > 20
                    || i.pools.iter().any(|p| !is_solana_address(&p.address))
            })
        {
            return Err(Fault::Source);
        }
        Ok(result)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn fixture() -> Value {
        let a = crate::domain::WSOL;
        let b = crate::domain::USDC_MINT;
        let p = crate::replay::PROBE_POOL;
        json!({"data":[{"id":format!("solana_{p}"),"type":"pool","attributes":{"address":p},"relationships":{"base_token":{"data":{"type":"token","id":format!("solana_{a}")}},"quote_token":{"data":{"type":"token","id":format!("solana_{b}")}}}}],"included":[{"type":"token","id":format!("solana_{a}"),"attributes":{"address":a,"name":"Fixture dog","symbol":"FDOG"}},{"type":"token","id":format!("solana_{b}"),"attributes":{"address":b,"name":"Fixture quote","symbol":"FQ"}}]})
    }
    #[tokio::test]
    async fn discovery_waiter_rechecks_cache_after_an_inflight_load() {
        let reader = Arc::new(super::super::synthetic_cached_reader());
        let guard = reader.market.lock().await;
        let task = tokio::spawn(serve(
            State(reader.clone()),
            Query(DiscoveryQuery::default()),
        ));
        tokio::time::sleep(Duration::from_millis(25)).await;
        reader.discovery_cache.lock().await.push_back(Cached {
            query: None,
            loaded: Instant::now(),
            result: parse(
                &fixture(),
                &DiscoveryQuery::default(),
                Utc::now().timestamp(),
            )
            .unwrap(),
        });
        drop(guard);
        assert!(
            tokio::time::timeout(Duration::from_millis(300), task)
                .await
                .unwrap()
                .unwrap()
                .is_ok(),
            "a concurrent discovery request must reuse the completed load"
        );
    }
    #[test]
    fn discovery_rejects_mixed_network_and_bad_identity() {
        let q = DiscoveryQuery::default();
        let mut raw = fixture();
        assert_eq!(parse(&raw, &q, 1).unwrap().items.len(), 1);
        raw["included"][0]["id"] = json!("eth_0x123");
        assert!(parse(&raw, &q, 1).is_err());
        let mut raw = fixture();
        raw["data"][0]["id"] = json!("wrong");
        assert!(parse(&raw, &q, 1).is_err());
        assert!(
            DiscoveryQuery {
                query: None,
                network: Some("eth".into())
            }
            .normalized()
            .is_err()
        );
    }
    #[test]
    fn discovery_matches_metadata_and_keeps_distinct_mints() {
        let q = DiscoveryQuery {
            query: Some("dog".into()),
            network: None,
        };
        let result = parse(&fixture(), &q, 1).unwrap();
        assert_eq!(result.items.len(), 1);
        assert_eq!(result.items[0].symbol.as_deref(), Some("FDOG"));
        assert_eq!(result.pools_returned, 1);
        assert_eq!(result.pages_examined, 1);
        let q = DiscoveryQuery {
            query: Some(crate::replay::PROBE_POOL.into()),
            network: None,
        };
        assert_eq!(parse(&fixture(), &q, 1).unwrap().items.len(), 2);
        let mut raw = fixture();
        raw["data"] = json!([]);
        raw["included"] = json!([]);
        assert!(parse(&raw, &q, 1).unwrap().items.is_empty());
    }
    #[tokio::test]
    async fn discovery_cache_is_query_bound_and_bounded_in_time() {
        let reader = synthetic_cached_reader();
        let q = DiscoveryQuery::default();
        let result = parse(&fixture(), &q, 1).unwrap();
        reader.discovery_cache.lock().await.push_back(Cached {
            query: None,
            loaded: Instant::now(),
            result,
        });
        assert!(cached(&reader, &q).await.is_some());
        assert!(
            cached(
                &reader,
                &DiscoveryQuery {
                    query: Some("other".into()),
                    network: None
                }
            )
            .await
            .is_none()
        );
        reader.discovery_cache.lock().await[0].loaded = Instant::now() - Duration::from_secs(61);
        assert!(cached(&reader, &q).await.is_none());
    }
}
