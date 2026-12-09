//! Read-only Mainnet transaction context; never certifies USD prices or trader identity.
use crate::{
    domain::is_solana_address,
    provider,
    token_story::{Fact, Story},
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    time::{Duration, Instant},
};
use tokio::sync::{Mutex, Semaphore};
const TOKEN: &str = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA";
const TOKEN_2022: &str = "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb";
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidenceCheck {
    pub field: String,
    pub state: String,
    pub detail: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenTransfer {
    pub program: String,
    pub mint: String,
    pub source: String,
    pub destination: String,
    pub raw_amount: String,
    pub decimals: u8,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventVerification {
    pub event_id: String,
    pub report_hash: String,
    pub mint: String,
    pub pool: String,
    pub kind: String,
    pub status: String,
    pub checked_at: i64,
    pub checks: Vec<EvidenceCheck>,
    pub transfers: Vec<TokenTransfer>,
    pub transfers_truncated: bool,
    pub limitations: Vec<String>,
}
fn check(field: &str, state: &str, detail: &str) -> EvidenceCheck {
    EvidenceCheck {
        field: field.into(),
        state: state.into(),
        detail: detail.into(),
    }
}
fn base(story: &Story, fact: &Fact, status: &str) -> EventVerification {
    EventVerification{event_id:fact.event_id(&story.mint,&story.pool),report_hash:story.report_hash.clone(),mint:story.mint.clone(),pool:story.pool.clone(),kind:fact.kind().into(),status:status.into(),checked_at:Utc::now().timestamp(),checks:vec![],transfers:vec![],transfers_truncated:false,
 limitations:vec!["USD valuation is supplied by CoinGecko and is not independently verified.".into(),"Transaction co-presence and token transfers do not prove which decoded swap instruction produced a provider trade.".into(),"No trader identity, motive or causal claim is inferred.".into()]}
}
struct Cached {
    signature: String,
    loaded: Instant,
    value: Value,
}
struct State {
    genesis: Option<Instant>,
    minute: Instant,
    requests: usize,
    cache: VecDeque<Cached>,
}
pub(crate) struct Verifier {
    client: reqwest::Client,
    endpoint: reqwest::Url,
    state: Mutex<State>,
    pending: Semaphore,
}
impl Verifier {
    pub fn new(endpoint: &str) -> Result<Self, provider::Failure> {
        Ok(Self {
            client: provider::secure_client()?,
            endpoint: provider::rpc_endpoint(endpoint)?,
            pending: Semaphore::new(crate::admission::MAX_PENDING),
            state: Mutex::new(State {
                genesis: None,
                minute: Instant::now(),
                requests: 0,
                cache: VecDeque::new(),
            }),
        })
    }
    pub async fn verify(
        &self,
        story: &Story,
        fact: &Fact,
        reported_amount: Option<&str>,
    ) -> EventVerification {
        if !matches!(fact, Fact::LargeObservedTrade { .. }) {
            let mut out = base(story, fact, "source_math_checked");
            out.checks = vec![
                check(
                    "report_integrity",
                    "passed",
                    "The immutable report hash and normalized source observations match.",
                ),
                check(
                    "calculation",
                    "passed",
                    "The exact-decimal rule was recalculated from the source observations.",
                ),
                check(
                    "onchain_price_or_volume",
                    "unverified",
                    "Pool prices and aggregate USD volume have not been independently reconstructed on-chain.",
                ),
            ];
            return out;
        }
        let Fact::LargeObservedTrade { signature, at, .. } = fact else {
            unreachable!()
        };
        let Some(signature) = signature else {
            let mut out = base(story, fact, "unavailable");
            out.checks.push(check(
                "signature",
                "unavailable",
                "The source did not supply a valid transaction signature.",
            ));
            return out;
        };
        let Ok(mut state) = crate::admission::lock(&self.state, &self.pending).await else {
            return unavailable(
                story,
                fact,
                "rpc_busy",
                "Another bounded RPC check is in progress. Try again shortly.",
            );
        };
        state
            .cache
            .retain(|e| e.loaded.elapsed() < Duration::from_secs(300));
        if let Some(entry) = state.cache.iter().find(|e| e.signature == *signature) {
            return inspect(story, fact, &entry.value, *at, signature, reported_amount);
        }
        if state.minute.elapsed() >= Duration::from_secs(60) {
            state.minute = Instant::now();
            state.requests = 0;
        }
        if state.requests >= 30 {
            return unavailable(
                story,
                fact,
                "rpc_rate_limit",
                "The reader permits at most 30 uncached RPC transactions per minute.",
            );
        }
        state.requests += 1;
        if state
            .genesis
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(300))
        {
            if provider::verify_genesis(&self.client, &self.endpoint)
                .await
                .is_err()
            {
                return unavailable(
                    story,
                    fact,
                    "mainnet_genesis",
                    "Mainnet genesis could not be verified. No transaction check was performed.",
                );
            }
            state.genesis = Some(Instant::now());
        }
        let response=self.client.post(self.endpoint.clone()).json(&json!({"jsonrpc":"2.0","id":1,"method":"getTransaction","params":[signature,{"encoding":"jsonParsed","commitment":"finalized","maxSupportedTransactionVersion":0}]})).send().await;
        let Ok(mut response) = response else {
            return unavailable(
                story,
                fact,
                "rpc_transport",
                "The configured RPC did not return a transaction response.",
            );
        };
        if !response.status().is_success() {
            return unavailable(
                story,
                fact,
                "rpc_http",
                "The configured RPC rejected or rate-limited the read-only request.",
            );
        }
        let mut bytes = vec![];
        loop {
            match response.chunk().await {
                Ok(Some(chunk)) => {
                    if bytes.len() + chunk.len() > 2 * 1024 * 1024 {
                        return unavailable(
                            story,
                            fact,
                            "rpc_size_limit",
                            "The transaction response exceeded the bounded parser limit.",
                        );
                    }
                    bytes.extend_from_slice(&chunk);
                }
                Ok(None) => break,
                Err(_) => {
                    return unavailable(
                        story,
                        fact,
                        "rpc_body",
                        "The RPC response body could not be read.",
                    );
                }
            }
        }
        let Ok(raw) = serde_json::from_slice::<Value>(&bytes) else {
            return unavailable(
                story,
                fact,
                "rpc_json",
                "The RPC response was not valid transaction JSON.",
            );
        };
        if raw["id"] != 1 || raw["jsonrpc"] != "2.0" || raw.get("error").is_some() {
            return unavailable(
                story,
                fact,
                "rpc_response",
                "The RPC did not return the requested transaction result.",
            );
        }
        let Some(value) = raw.get("result").filter(|v| v.is_object()) else {
            return unavailable(
                story,
                fact,
                "transaction_not_found",
                "The RPC returned no finalized transaction. This does not establish that it never existed.",
            );
        };
        let out = inspect(story, fact, value, *at, signature, reported_amount);
        if state.cache.len() >= 32 {
            state.cache.pop_front();
        }
        state.cache.push_back(Cached {
            signature: signature.clone(),
            loaded: Instant::now(),
            value: value.clone(),
        });
        out
    }
}
fn unavailable(story: &Story, fact: &Fact, field: &str, detail: &str) -> EventVerification {
    let mut out = base(story, fact, "unavailable");
    out.checks.push(check(field, "unavailable", detail));
    out
}
fn inspect(
    story: &Story,
    fact: &Fact,
    tx: &Value,
    at: i64,
    signature: &str,
    amount: Option<&str>,
) -> EventVerification {
    let mut out = base(story, fact, "context_checked");
    let keys: Vec<_> = tx
        .pointer("/transaction/message/accountKeys")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|k| k.as_str().or_else(|| k["pubkey"].as_str()))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let signed = tx
        .pointer("/transaction/signatures")
        .and_then(Value::as_array)
        .map(|a| a.iter().any(|v| v.as_str() == Some(signature)));
    let succeeded = tx.pointer("/meta/err").map(Value::is_null);
    let time = tx["blockTime"].as_i64();
    let balances: Vec<_> = ["preTokenBalances", "postTokenBalances"]
        .iter()
        .flat_map(|name| tx["meta"][*name].as_array().into_iter().flatten())
        .collect();
    let mint = if ["preTokenBalances", "postTokenBalances"]
        .iter()
        .any(|n| tx["meta"][*n].is_array())
    {
        Some(balances.iter().any(|b| b["mint"] == story.mint))
    } else {
        None
    };
    for (field, ok, detail) in [
        (
            "signature",
            signed,
            "The returned transaction contains the reported signature.",
        ),
        (
            "transaction_status",
            succeeded,
            "The finalized transaction succeeded.",
        ),
        (
            "mint_context",
            mint,
            "The requested mint appears in transaction token balances.",
        ),
        (
            "pool_context",
            tx.pointer("/transaction/message/accountKeys")
                .and_then(Value::as_array)
                .map(|_| keys.contains(&story.pool)),
            "The selected pool address appears in the transaction account keys.",
        ),
    ] {
        let state = match ok {
            Some(true) => "passed",
            Some(false) => "failed",
            None => "unavailable",
        };
        let detail = match ok {
            Some(true) => detail.to_owned(),
            Some(false) => format!("Did not match: {detail}"),
            None => format!("Required RPC metadata was unavailable: {detail}"),
        };
        out.checks.push(check(field, state, &detail));
    }
    out.checks.push(check(
        "timestamp",
        if time == Some(at) {
            "passed"
        } else if time.is_none() {
            "unavailable"
        } else {
            "failed"
        },
        "RPC block time is compared exactly with the provider event timestamp.",
    ));
    let transfers = decode_transfers(tx, &keys, &story.mint);
    if let Some(amount) = amount {
        let matched = transfers.iter().any(|t| amount_matches(t, amount));
        out.checks.push(check("reported_token_amount",if matched{"passed"}else if transfers.is_empty(){"unavailable"}else{"unverified"},if matched{"The reported token amount appears in a decoded SPL token transfer."}else{"No supported exact matching token transfer was established; routed swaps, transfer fees and unsupported parsing can affect this comparison."}));
    }
    out.transfers_truncated = transfers.len() > 16;
    out.transfers = transfers.into_iter().take(16).collect();
    if out.checks.iter().take(5).any(|c| c.state == "failed") {
        out.status = "context_mismatch".into()
    } else if out.checks.iter().take(5).any(|c| c.state == "unavailable") {
        out.status = "unavailable".into()
    }
    out.checks.push(check(
        "usd_valuation",
        "unverified",
        "USD value is source-supplied, not verified by token transfer amounts.",
    ));
    out.checks.push(check(
        "swap_instruction",
        "unverified",
        "No program-specific swap instruction or pool-vault attribution has been certified.",
    ));
    out
}
fn decode_transfers(tx: &Value, keys: &[String], mint: &str) -> Vec<TokenTransfer> {
    let mut identities: BTreeMap<String, (String, u8)> = BTreeMap::new();
    let mut conflicting = std::collections::HashSet::new();
    for name in ["preTokenBalances", "postTokenBalances"] {
        for b in tx["meta"][name].as_array().into_iter().flatten() {
            let (Some(i), Some(m), Some(d)) = (
                b["accountIndex"].as_u64(),
                b["mint"].as_str(),
                b["uiTokenAmount"]["decimals"]
                    .as_u64()
                    .and_then(|v| u8::try_from(v).ok()),
            ) else {
                continue;
            };
            if !is_solana_address(m) {
                continue;
            }
            if let Some(key) = keys.get(i as usize) {
                if identities
                    .get(key)
                    .is_some_and(|old| old != &(m.to_owned(), d))
                {
                    conflicting.insert(key.clone());
                }
                identities.insert(key.clone(), (m.into(), d));
            }
        }
    }
    let outer = tx
        .pointer("/transaction/message/instructions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    let inner = tx
        .pointer("/meta/innerInstructions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .flat_map(|r| r["instructions"].as_array().into_iter().flatten());
    let mut out = vec![];
    for instruction in outer.chain(inner).take(1024) {
        let Some(program) = instruction["programId"]
            .as_str()
            .filter(|p| matches!(*p, TOKEN | TOKEN_2022))
        else {
            continue;
        };
        let info = &instruction["parsed"]["info"];
        let kind = instruction["parsed"]["type"].as_str();
        let (Some(source), Some(destination)) =
            (info["source"].as_str(), info["destination"].as_str())
        else {
            continue;
        };
        if !is_solana_address(source)
            || !is_solana_address(destination)
            || conflicting.contains(source)
            || conflicting.contains(destination)
        {
            continue;
        }
        let record = if kind == Some("transferChecked") {
            match (
                info["mint"].as_str(),
                info["tokenAmount"]["amount"].as_str(),
                info["tokenAmount"]["decimals"]
                    .as_u64()
                    .and_then(|v| u8::try_from(v).ok()),
            ) {
                (Some(m), Some(a), Some(d)) => Some((m.to_owned(), a.to_owned(), d)),
                _ => None,
            }
        } else if kind == Some("transfer") {
            identities
                .get(source)
                .or_else(|| identities.get(destination))
                .and_then(|(m, d)| info["amount"].as_str().map(|a| (m.clone(), a.into(), *d)))
        } else {
            None
        };
        let Some((m, amount, d)) = record else {
            continue;
        };
        if m != mint || amount.parse::<u64>().is_err() {
            continue;
        }
        if [source, destination]
            .iter()
            .any(|k| identities.get(*k).is_some_and(|v| v != &(m.clone(), d)))
        {
            continue;
        }
        out.push(TokenTransfer {
            program: program.into(),
            mint: m,
            source: source.into(),
            destination: destination.into(),
            raw_amount: amount,
            decimals: d,
        });
    }
    out
}
fn amount_matches(t: &TokenTransfer, reported: &str) -> bool {
    let Some((units, scale)) = crate::decimal::decimal_parts(reported) else {
        return false;
    };
    let Ok(raw) = t.raw_amount.parse::<u64>() else {
        return false;
    };
    num_bigint::BigUint::from(raw) * num_bigint::BigUint::from(10u32).pow(scale)
        == units * num_bigint::BigUint::from(10u32).pow(t.decimals as u32)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn synthetic_story() -> Story {
        let mut w = crate::history::HistoricalWindow {
            replay: crate::replay::Case {
                id: "unit".into(),
                mode: crate::domain::Mode::Live,
                title: "Synthetic RPC parser case".into(),
                pool: crate::replay::PROBE_POOL.into(),
                starts_at: 1800000000,
                ends_at: 1800003600,
                collected_at: 1800003600,
                candles: vec![],
                events: vec![],
                expected_buckets: 1,
                trades_bounded: true,
                source: None,
            },
            price_mint: crate::domain::WSOL.into(),
            trade_coverage: crate::history::TradeCoverage::Unavailable,
            observation_hash: String::new(),
        };
        w.seal();
        crate::token_story::analyze(&w, crate::domain::WSOL).unwrap()
    }
    #[tokio::test]
    async fn rpc_waiter_rechecks_the_completed_transaction() {
        let v = std::sync::Arc::new(Verifier::new("https://api.mainnet-beta.solana.com").unwrap());
        let s = synthetic_story();
        let signature = bs58::encode([1u8; 64]).into_string();
        let f = Fact::LargeObservedTrade {
            trade_id: "synthetic".into(),
            at: 1800000000,
            volume_usd: "10000".into(),
            signature: Some(signature.clone()),
            direction: "buy".into(),
            from_mint: crate::domain::USDC_MINT.into(),
            to_mint: s.mint.clone(),
        };
        let mut guard = v.state.lock().await;
        let other = v.clone();
        let story = s.clone();
        let task = tokio::spawn(async move { other.verify(&story, &f, None).await });
        tokio::time::sleep(Duration::from_millis(25)).await;
        guard.cache.push_back(Cached {signature:signature.clone(),loaded:Instant::now(),
            value:json!({"slot":1,"blockTime":1800000000,"transaction":{"signatures":[signature],"message":{"accountKeys":[s.pool],"instructions":[]}},
                "meta":{"err":null,"preTokenBalances":[{"mint":s.mint}],"postTokenBalances":[]}})});
        drop(guard);
        assert_eq!(
            tokio::time::timeout(Duration::from_millis(300), task)
                .await
                .unwrap()
                .unwrap()
                .status,
            "context_checked",
            "concurrent checks must reuse the completed transaction"
        );
    }
    #[test]
    fn rpc_context_checks_do_not_certify_usd_or_the_swap_instruction() {
        let s = synthetic_story();
        let signature = bs58::encode([1u8; 64]).into_string();
        let f = Fact::LargeObservedTrade {
            trade_id: "unit".into(),
            at: 1800000000,
            volume_usd: "10000".into(),
            signature: Some(signature.clone()),
            direction: "buy".into(),
            from_mint: crate::domain::USDC_MINT.into(),
            to_mint: s.mint.clone(),
        };
        let mut tx = json!({"slot":1,"blockTime":1800000000,"transaction":{"signatures":[signature],"message":{"accountKeys":[s.pool],"instructions":[]}},"meta":{"err":null,"preTokenBalances":[{"mint":s.mint}],"postTokenBalances":[]}});
        let v = inspect(&s, &f, &tx, 1800000000, &signature, None);
        assert_eq!(v.status, "context_checked");
        assert!(
            v.checks
                .iter()
                .any(|c| c.field == "usd_valuation" && c.state == "unverified")
        );
        assert!(
            v.checks
                .iter()
                .any(|c| c.field == "swap_instruction" && c.state == "unverified")
        );
        tx["blockTime"] = json!(1800000001);
        assert_eq!(
            inspect(&s, &f, &tx, 1800000000, &signature, None).status,
            "context_mismatch"
        );
        tx["blockTime"] = json!(1800000000);
        tx["meta"].as_object_mut().unwrap().remove("err");
        assert_eq!(
            inspect(&s, &f, &tx, 1800000000, &signature, None).status,
            "unavailable"
        );
    }
    #[tokio::test]
    async fn rpc_slow_or_rejected_response_is_unavailable_not_verified() {
        use axum::{Json, Router, routing::post};
        for (status, slow, field) in [
            (503, false, "rpc_http"),
            (429, false, "rpc_http"),
            (200, true, "rpc_transport"),
        ] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let app = Router::new().route(
                "/",
                post(move || async move {
                    if slow {
                        tokio::time::sleep(Duration::from_millis(500)).await;
                    }
                    (
                        axum::http::StatusCode::from_u16(status).unwrap(),
                        Json(json!({"jsonrpc":"2.0","id":1,"result":null})),
                    )
                }),
            );
            let task = tokio::spawn(async move {
                axum::serve(listener, app).await.unwrap();
            });
            let mut verifier = Verifier::new("https://api.mainnet-beta.solana.com").unwrap();
            verifier.endpoint = format!("http://{address}").parse().unwrap();
            verifier.client = reqwest::Client::builder()
                .no_proxy()
                .timeout(Duration::from_millis(80))
                .build()
                .unwrap();
            verifier.state.lock().await.genesis = Some(Instant::now());
            let s = synthetic_story();
            let f = Fact::LargeObservedTrade {
                trade_id: "synthetic".into(),
                at: 1800000000,
                volume_usd: "10000".into(),
                signature: Some(bs58::encode([1u8; 64]).into_string()),
                direction: "buy".into(),
                from_mint: crate::domain::USDC_MINT.into(),
                to_mint: s.mint.clone(),
            };
            let v = verifier.verify(&s, &f, None).await;
            assert_eq!(v.status, "unavailable");
            assert!(
                v.checks
                    .iter()
                    .any(|c| c.field == field && c.state == "unavailable")
            );
            assert!(!v.checks.iter().any(|c| c.state == "passed"));
            assert!(verifier.state.lock().await.cache.is_empty());
            task.abort();
        }
    }
    #[tokio::test]
    async fn wrong_genesis_never_reaches_a_transaction_check() {
        use axum::{Json, Router, routing::post};
        let requests = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let seen = requests.clone();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let app = Router::new().route(
            "/",
            post(move |Json(body): Json<Value>| {
                seen.lock()
                    .unwrap()
                    .push(body["method"].as_str().unwrap().to_string());
                async { Json(json!({"jsonrpc":"2.0","id":1,"result":"synthetic-wrong-genesis"})) }
            }),
        );
        let task = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let mut verifier = Verifier::new("https://api.mainnet-beta.solana.com").unwrap();
        verifier.endpoint = format!("http://{address}").parse().unwrap();
        verifier.client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(1))
            .build()
            .unwrap();
        let s = synthetic_story();
        let f = Fact::LargeObservedTrade {
            trade_id: "synthetic".into(),
            at: 1800000000,
            volume_usd: "10000".into(),
            signature: Some(bs58::encode([1u8; 64]).into_string()),
            direction: "buy".into(),
            from_mint: crate::domain::USDC_MINT.into(),
            to_mint: s.mint.clone(),
        };
        let v = verifier.verify(&s, &f, None).await;
        assert_eq!(v.status, "unavailable");
        assert!(v.checks.iter().any(|c| c.field == "mainnet_genesis"));
        assert_eq!(requests.lock().unwrap().as_slice(), ["getGenesisHash"]);
        assert!(verifier.state.lock().await.genesis.is_none());
        task.abort();
    }
    #[test]
    fn exact_transfer_amount_has_no_float_rounding() {
        let t = TokenTransfer {
            program: TOKEN.into(),
            mint: crate::domain::WSOL.into(),
            source: crate::domain::WSOL.into(),
            destination: crate::domain::USDC_MINT.into(),
            raw_amount: "1000000001".into(),
            decimals: 9,
        };
        assert!(amount_matches(&t, "1.000000001"));
        assert!(!amount_matches(&t, "1.000000002"));
        assert!(!amount_matches(&t, "NaN"));
    }
    #[test]
    fn wrong_program_or_conflicting_balance_metadata_is_not_decoded() {
        let keys = vec![crate::domain::WSOL.into(), crate::domain::USDC_MINT.into()];
        let mut tx = json!({"transaction":{"message":{"instructions":[{"programId":TOKEN,"parsed":{"type":"transferChecked","info":{"source":keys[0],"destination":keys[1],"mint":crate::domain::WSOL,"tokenAmount":{"amount":"1","decimals":9}}}}]}},"meta":{"preTokenBalances":[{"accountIndex":0,"mint":crate::domain::WSOL,"uiTokenAmount":{"decimals":9}}],"postTokenBalances":[]}});
        assert_eq!(decode_transfers(&tx, &keys, crate::domain::WSOL).len(), 1);
        tx["transaction"]["message"]["instructions"][0]["programId"] =
            json!(crate::domain::USDC_MINT);
        assert!(decode_transfers(&tx, &keys, crate::domain::WSOL).is_empty());
        tx["transaction"]["message"]["instructions"][0]["programId"] = json!(TOKEN);
        tx["meta"]["postTokenBalances"] = json!([{"accountIndex":0,"mint":crate::domain::USDC_MINT,"uiTokenAmount":{"decimals":6}}]);
        assert!(decode_transfers(&tx, &keys, crate::domain::WSOL).is_empty());
    }
}
