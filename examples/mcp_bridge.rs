// Generic MCP client for model-directed acceptance. No prescribed tool workflow.
use rmcp::{
    ClientLifecycleMode, ClientServiceExt,
    model::{CallToolRequestParams, ClientConfig, ProtocolVersion},
    transport::{
        StreamableHttpClientTransport, streamable_http_client::StreamableHttpClientTransportConfig,
    },
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    env,
    io::{Read, Write},
    time::{Duration, Instant},
};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Command {
    op: String,
    name: Option<String>,
    arguments: Option<serde_json::Map<String, Value>>,
}
#[tokio::main]
async fn main() {
    match run().await {
        Ok(value) => println!("{value}"),
        Err(stage) => {
            eprintln!("Private MCP bridge failed: {stage}");
            std::process::exit(1);
        }
    }
}
async fn run() -> Result<Value, &'static str> {
    let mut bytes = Vec::new();
    std::io::stdin()
        .take(65537)
        .read_to_end(&mut bytes)
        .map_err(|_| "input")?;
    if bytes.len() > 65536 {
        return Err("input exceeds64KiB");
    }
    let cmd: Command = serde_json::from_slice(&bytes).map_err(|_| "invalid command JSON")?;
    if !matches!(cmd.op.as_str(), "list" | "call") {
        return Err("unsupported operation");
    }
    if cmd.op == "call" && cmd.name.is_none() {
        return Err("tool name required");
    }
    let token =
        env::var("MEMETRAIL_AGENT_TOKEN").map_err(|_| "private credential configuration")?;
    let base = env::var("AGENT_URL").map_err(|_| "private endpoint configuration")?;
    let http = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|_| "HTTP client")?;
    let transport = StreamableHttpClientTransport::with_client(
        http,
        StreamableHttpClientTransportConfig::with_uri(format!("{base}/mcp"))
            .auth_header(token.clone()),
    );
    let client = ClientConfig::default()
        .serve_with_lifecycle(
            transport,
            ClientLifecycleMode::Discover {
                preferred_versions: vec![ProtocolVersion::V_2026_07_28],
            },
        )
        .await
        .map_err(|_| "SDK protocol connection")?;
    let started = chrono::Utc::now().to_rfc3339();
    let clock = Instant::now();
    let output = if cmd.op == "list" {
        let tools = client.list_tools(None).await.map_err(|_| "tools/list")?;
        json!({"tools":tools.tools})
    } else {
        let reply = client
            .call_tool(
                CallToolRequestParams::new(cmd.name.clone().unwrap())
                    .with_arguments(cmd.arguments.clone().unwrap_or_default()),
            )
            .await
            .map_err(|_| "tools/call protocol error")?;
        json!({"isError":reply.is_error.unwrap_or(false),"structuredContent":reply.structured_content})
    };
    let mut params = serde_json::Map::new();
    for (k, v) in cmd.arguments.unwrap_or_default() {
        if [
            "query",
            "mint",
            "pool",
            "poolA",
            "poolB",
            "poolC",
            "endUtc",
            "hours",
            "network",
            "reportHash",
            "eventId",
        ]
        .contains(&k.as_str())
            && v.as_str() != Some(&token)
        {
            params.insert(k, v);
        }
    }
    let d = &output["structuredContent"]["data"];
    let row = json!({"at":started,"runId":env::var("AGENT_RUN_ID").unwrap_or_else(|_|"unspecified".into()),"protocol":"2026-07-28","op":cmd.op,"tool":cmd.name,"parameters":params,"durationMs":clock.elapsed().as_millis(),"isError":output.get("isError"),"resultSha256":memetrail::domain::sha256(serde_json::to_vec(&output).map_err(|_|"result hash")?),"toolNames":output["tools"].as_array().map(|a|a.iter().map(|t|t["name"].clone()).collect::<Vec<_>>()),"reportHash":d["story"]["reportHash"],"eventIndex":d["eventIndex"],"coverage":d["story"]["coverage"],"comparison":d["rows"].as_array().map(|a|a.iter().map(|r|json!({"pool":r["pool"],"reportHash":r["story"]["reportHash"],"coverage":r["story"]["coverage"],"error":r["error"]})).collect::<Vec<_>>()),"eventId":d["eventId"],"verificationReportHash":d["reportHash"],"verificationStatus":d["status"],"errorCode":output["structuredContent"]["error"]["code"],"rawProviderDataSaved":false});
    if let Ok(path) = env::var("MEMETRAIL_AGENT_AUDIT") {
        let mut options = std::fs::OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(path).map_err(|_| "metadata journal")?;
        if file.metadata().map_err(|_| "journal bound")?.len() > 1024 * 1024 {
            return Err("metadata journal exceeds bound");
        }
        writeln!(file, "{row}").map_err(|_| "metadata journal write")?;
    }
    client.cancel().await.map_err(|_| "SDK cleanup")?;
    Ok(
        json!({"transport":"official rmcp3.12.1 StreamableHTTP","protocol":"2026-07-28","result":output}),
    )
}
