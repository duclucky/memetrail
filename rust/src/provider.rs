use crate::domain::MAINNET_GENESIS;
use chrono::{DateTime, Utc};
use reqwest::{Client, Url, redirect::Policy};
use serde::Deserialize;
use serde_json::json;
use std::time::Duration;
#[derive(Clone, Copy, Debug)]
pub enum Failure {
    InvalidRpc,
    RpcUnavailable,
    RpcGenesisRejected,
    WrongGenesis,
}
#[derive(Deserialize)]
struct RpcGenesis {
    id: u64,
    jsonrpc: String,
    result: String,
}
pub(crate) fn retry_hint(value: &str, now: DateTime<Utc>) -> Duration {
    value
        .parse::<u64>()
        .ok()
        .map(Duration::from_secs)
        .or_else(|| {
            DateTime::parse_from_rfc2822(value).ok().map(|date| {
                Duration::from_secs((date.with_timezone(&Utc) - now).num_seconds().max(0) as u64)
            })
        })
        .unwrap_or_default()
}

pub fn secure_client() -> Result<Client, Failure> {
    Client::builder()
        .https_only(true)
        .redirect(Policy::none())
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|_| Failure::RpcUnavailable)
}
pub fn rpc_endpoint(value: &str) -> Result<Url, Failure> {
    let url = Url::parse(value).map_err(|_| Failure::InvalidRpc)?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err(Failure::InvalidRpc);
    }
    Ok(url)
}
pub async fn verify_genesis(client: &Client, endpoint: &Url) -> Result<(), Failure> {
    let response = client
        .post(endpoint.clone())
        .json(&json!({
            "jsonrpc":"2.0", "id":1, "method":"getGenesisHash", "params":[]
        }))
        .send()
        .await
        .map_err(genesis_transport_failure)?;
    let status = response.status();
    if matches!(status.as_u16(), 429 | 500 | 502..=504) {
        return Err(Failure::RpcUnavailable);
    }
    if !status.is_success() {
        return Err(Failure::RpcGenesisRejected);
    }
    let result: RpcGenesis =
        crate::bounded_json::read(response, crate::bounded_json::GENESIS_BYTES)
            .await
            .map_err(|failure| match failure {
                crate::bounded_json::Failure::Transport | crate::bounded_json::Failure::Timeout => {
                    Failure::RpcUnavailable
                }
                _ => Failure::RpcGenesisRejected,
            })?;
    validate_genesis(result)
}

fn genesis_transport_failure(error: reqwest::Error) -> Failure {
    if error.is_connect() || error.is_timeout() || error.is_body() {
        Failure::RpcUnavailable
    } else {
        Failure::RpcGenesisRejected
    }
}

fn validate_genesis(result: RpcGenesis) -> Result<(), Failure> {
    if result.id != 1 || result.jsonrpc != "2.0" || result.result != MAINNET_GENESIS {
        return Err(Failure::WrongGenesis);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_wrong_cluster_and_invalid_genesis_envelope() {
        for (id, version, genesis) in [
            (2, "2.0", MAINNET_GENESIS),
            (1, "1.0", MAINNET_GENESIS),
            (1, "2.0", "not-mainnet"),
        ] {
            assert!(
                validate_genesis(RpcGenesis {
                    id,
                    jsonrpc: version.into(),
                    result: genesis.into()
                })
                .is_err()
            );
        }
        assert!(
            validate_genesis(RpcGenesis {
                id: 1,
                jsonrpc: "2.0".into(),
                result: MAINNET_GENESIS.into()
            })
            .is_ok()
        );
    }
    #[test]
    fn rpc_config_has_no_credential_userinfo_or_redirect_scheme() {
        for url in [
            "http://example.com",
            "https://u:p@example.com",
            "https://example.com/#fragment",
        ] {
            assert!(rpc_endpoint(url).is_err())
        }
        assert!(rpc_endpoint("https://api.mainnet-beta.solana.com").is_ok());
    }
}

#[cfg(test)]
#[tokio::test]
async fn stability_genesis_rejects_oversized_json_even_with_valid_result() {
    let body = format!(
        r#"{{"id":1,"jsonrpc":"2.0","result":"{}","padding":"{}"}}"#,
        MAINNET_GENESIS,
        "x".repeat(20000)
    );
    let router = axum::Router::new().route(
        "/",
        axum::routing::post(move || {
            let b = body.clone();
            async move { b }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let result = verify_genesis(
        &Client::new(),
        &Url::parse(&format!("http://{address}/")).unwrap(),
    )
    .await;
    task.abort();
    assert!(
        result.is_err(),
        "genesis must reject body over16KiB before parsing"
    );
}
