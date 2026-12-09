// Opt-in private integration probe. Never prints credentials or raw observations.
use rmcp::{
    ClientLifecycleMode, ClientServiceExt,
    model::{CallToolRequestParams, ClientConfig, ProtocolVersion},
    transport::{
        StreamableHttpClientTransport, streamable_http_client::StreamableHttpClientTransportConfig,
    },
};
use serde_json::{Value, json};
use std::{
    env,
    time::{Duration, Instant},
};
#[tokio::main]
async fn main() {
    match run().await {
        Ok(receipt) => println!("{receipt}"),
        Err(stage) => {
            eprintln!("Private SDK probe failed at stage: {stage}");
            std::process::exit(1);
        }
    }
}
async fn run() -> Result<Value, &'static str> {
    let base = env::var("AGENT_URL").map_err(|_| "private endpoint configuration")?;
    let token =
        env::var("MEMETRAIL_AGENT_TOKEN").map_err(|_| "private credential configuration")?;
    let legacy = env::var("PROTOCOL").is_ok_and(|v| v == "legacy");
    let http = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|_| "HTTP client")?;
    let transport = StreamableHttpClientTransport::with_client(
        http.clone(),
        StreamableHttpClientTransportConfig::with_uri(format!("{base}/mcp"))
            .auth_header(token.clone()),
    );
    let lifecycle = if legacy {
        ClientLifecycleMode::Initialize
    } else {
        ClientLifecycleMode::Discover {
            preferred_versions: vec![ProtocolVersion::V_2026_07_28],
        }
    };
    let config = if legacy {
        ClientConfig::default().with_protocol_version(ProtocolVersion::V_2025_11_25)
    } else {
        ClientConfig::default()
    };
    let client = config
        .serve_with_lifecycle(transport, lifecycle)
        .await
        .map_err(|e| {
            let text = e.to_string();
            let markers: Vec<_> = [
                "401",
                "403",
                "400",
                "404",
                "405",
                "connection",
                "dns",
                "decode",
                "JSON",
                "protocol",
                "builder",
                "send",
                "certificate",
                "refused",
                "timed out",
                "invalid",
                "Header",
            ]
            .into_iter()
            .filter(|word| text.to_lowercase().contains(&word.to_lowercase()))
            .collect();
            eprintln!("SDK diagnostic markers: {}", markers.join(","));
            "SDK protocol connection"
        })?;
    let catalog = client
        .list_tools(None)
        .await
        .map_err(|_| "SDK tools/list")?;
    let names: std::collections::HashSet<_> =
        catalog.tools.iter().map(|t| t.name.as_ref()).collect();
    if names
        != std::collections::HashSet::from([
            "discover_token",
            "investigate_token",
            "compare_pools",
            "verify_event",
        ])
    {
        return Err("tool catalog");
    }
    macro_rules! call {
        ($name:expr,$args:expr) => {{
            let result = client
                .call_tool(
                    CallToolRequestParams::new($name)
                        .with_arguments($args.as_object().ok_or("tool arguments")?.clone()),
                )
                .await
                .map_err(|_| $name)?;
            if result.is_error == Some(true) {
                return Err($name);
            }
            result.structured_content.ok_or("structured tool result")?
        }};
    }
    let mint = "SPCXxcqXj6e5dJDVNovHN8744zkbhM2bYudU45BimGb";
    let pool = "FjuBy7jjf9DXj9d3R7cHpvcnoFW2iQxf7F7P3vqx4Jza";
    let start = Instant::now();
    let discovery = call!("discover_token", json!({"query":mint,"network":"solana"}));
    if !discovery["data"]["items"]
        .as_array()
        .ok_or("discovery items")?
        .iter()
        .any(|r| r["mint"] == mint)
    {
        return Err("exact mint discovery");
    }
    let query =
        json!({"mint":mint,"pool":pool,"endUtc":"2026-12-08T01:00","hours":6,"network":"solana"});
    let report = call!("investigate_token", query.clone());
    let hash = report["data"]["story"]["reportHash"]
        .as_str()
        .ok_or("report hash")?;
    let typed: memetrail::token_story::Story =
        serde_json::from_value(report["data"]["story"].clone())
            .map_err(|_| "typed exact-decimal report")?;
    if !typed.has_valid_hash() || typed.mint != mint || typed.pool != pool {
        return Err("normalized report hash and identity");
    }
    // Refetches may legitimately change after provider corrections or parser fixes.
    // An operator can still pin a known current report for retained-snapshot checks.
    if env::var("EXPECTED_REPORT_HASH").is_ok_and(|expected| hash != expected) {
        return Err("operator-pinned report hash");
    }
    let secondary = report["data"]["markets"]
        .as_array()
        .ok_or("discovered pool catalog")?
        .iter()
        .find_map(|p| p["address"].as_str().filter(|p| *p != pool))
        .ok_or("secondary discovered pool")?;
    let comparison = call!(
        "compare_pools",
        json!({"mint":mint,"poolA":pool,"poolB":secondary,"endUtc":"2026-12-08T01:00","hours":6,"network":"solana"})
    );
    let rows = comparison["data"]["rows"]
        .as_array()
        .ok_or("comparison rows")?;
    if rows.len() != 2 || rows[0]["story"]["reportHash"] != hash {
        return Err("comparison identity");
    }
    let event = report["data"]["eventIndex"]
        .as_array()
        .ok_or("event index")?
        .iter()
        .find(|e| e["kind"] == "large_observed_trade")
        .or_else(|| report["data"]["eventIndex"].as_array()?.first())
        .ok_or("event evidence")?;
    let mut verify = query.clone();
    verify["eventId"] = event["eventId"].clone();
    verify["reportHash"] = json!(hash);
    let verification = call!("verify_event", verify.clone());
    if verification["data"]["reportHash"] != hash
        || verification["data"]["eventId"] != event["eventId"]
        || verification["data"]["status"] != "context_checked"
    {
        eprintln!(
            "VERIFICATION_DIAGNOSTIC={}",
            json!({
                "status":verification["data"]["status"],
                "reportHashMatches":verification["data"]["reportHash"]==hash,
                "eventIdMatches":verification["data"]["eventId"]==event["eventId"],
                "checks":verification["data"]["checks"].as_array().map(|checks|
                    checks.iter().map(|c|json!({"field":c["field"],"state":c["state"]})).collect::<Vec<_>>())
            })
        );
        return Err("report-bound Mainnet evidence");
    }
    let mut url =
        reqwest::Url::parse(&format!("{base}/v1/stories/window")).map_err(|_| "REST endpoint")?;
    for (key, value) in query.as_object().unwrap() {
        url.query_pairs_mut().append_pair(
            key,
            &value
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| value.to_string()),
        );
    }
    let rest = http
        .get(url)
        .bearer_auth(&token)
        .send()
        .await
        .map_err(|_| "authenticated REST")?
        .error_for_status()
        .map_err(|_| "REST status")?
        .json::<Value>()
        .await
        .map_err(|_| "REST JSON")?;
    if rest != report {
        return Err("exact REST/MCP report equality");
    }
    verify["reportHash"] = json!("0".repeat(64));
    let expired = client
        .call_tool(
            CallToolRequestParams::new("verify_event")
                .with_arguments(verify.as_object().unwrap().clone()),
        )
        .await
        .map_err(|_| "changed-report protocol result")?;
    if expired.is_error != Some(true)
        || expired
            .structured_content
            .as_ref()
            .ok_or("changed-report structured result")?["error"]["code"]
            != "REPORT_CHANGED"
    {
        return Err("changed-report409 semantics");
    }
    let receipt = json!({"pass":true,"protocol":if legacy{"2025-11-25"}else{"2026-07-28"},"client":"official rmcp3.12.1","toolsListed":4,"dataActions":6,"exactMint":mint,"reportHash":hash,"eventId":event["eventId"],"comparisonPools":[pool,secondary],"comparisonCoverage":rows.iter().map(|r|json!({"pool":r["pool"],"coverage":r["story"]["coverage"],"error":r["error"]})).collect::<Vec<_>>(),"verificationStatus":verification["data"]["status"],"verificationChecks":verification["data"]["checks"],"restMcpExactEquality":true,"changedReportExplicitError":true,"durationMs":start.elapsed().as_millis(),"rawDataSaved":false,"credentialPrinted":false});
    client.cancel().await.map_err(|_| "SDK cleanup")?;
    Ok(receipt)
}
