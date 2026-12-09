use memetrail::{agent, history, provider, server};
use std::{
    env,
    net::{IpAddr, SocketAddr},
    process::ExitCode,
    time::Duration,
};
#[tokio::main]
async fn main() -> ExitCode {
    let _ = dotenvy::dotenv();
    let args: Vec<_> = env::args().skip(1).collect();
    match args.as_slice() {
        [cmd] if cmd == "serve" => serve(false, false).await,
        [cmd] if cmd == "serve-history" => serve(true, false).await,
        [cmd] if cmd == "serve-agent" => serve(false, true).await,
        [cmd] if cmd == "healthcheck" => healthcheck().await,
        _ => {
            eprintln!("Usage: memetrail serve | serve-history | serve-agent | healthcheck");
            ExitCode::from(2)
        }
    }
}
async fn serve(reader: bool, private_agent: bool) -> ExitCode {
    let default = if private_agent {
        "0.0.0.0:3002"
    } else if reader {
        "0.0.0.0:3031"
    } else {
        "0.0.0.0:3000"
    };
    let Ok(address) = env::var("MEMETRAIL_BIND")
        .unwrap_or_else(|_| default.into())
        .parse::<SocketAddr>()
    else {
        eprintln!("Invalid MEMETRAIL_BIND");
        return ExitCode::from(2);
    };
    let app = if reader {
        let (Ok(db), Ok(key), Ok(rpc)) = (
            env::var("DATABASE_URL"),
            env::var("COINGECKO_PRO_API_KEY"),
            env::var("SOLANA_RPC_URL"),
        ) else {
            eprintln!("Private history configuration is incomplete");
            return ExitCode::from(2);
        };
        let valid = async {
            let client = provider::secure_client()?;
            let endpoint = provider::rpc_endpoint(&rpc)?;
            provider::verify_genesis(&client, &endpoint).await
        }
        .await;
        if valid.is_err() {
            eprintln!("Solana Mainnet genesis verification failed");
            return ExitCode::FAILURE;
        }
        let db = match sqlx::postgres::PgPoolOptions::new()
            .max_connections(4)
            .acquire_timeout(Duration::from_secs(5))
            .connect(&db)
            .await
        {
            Ok(db) => db,
            Err(_) => {
                eprintln!("Quota database is unavailable");
                return ExitCode::FAILURE;
            }
        };
        match history::router(db, &key, &rpc) {
            Ok(app) => app,
            Err(_) => {
                eprintln!("Market provider configuration is invalid");
                return ExitCode::FAILURE;
            }
        }
    } else if private_agent {
        let Ok(path) = env::var("MEMETRAIL_AGENT_ACCESS_FILE") else {
            eprintln!("Private agent access configuration is required");
            return ExitCode::from(2);
        };
        let access = match agent::Access::load(std::path::Path::new(&path)) {
            Ok(access) => access,
            Err(message) => {
                eprintln!("{message}");
                return ExitCode::from(2);
            }
        };
        let client = match history::Client::new() {
            Ok(client) => client,
            Err(_) => return ExitCode::FAILURE,
        };
        agent::app(access, Some(client))
    } else {
        let proxy = match env::var("MEMETRAIL_TRUSTED_PROXY_IP") {
            Err(env::VarError::NotPresent) => None,
            Ok(v) if v.is_empty() => None,
            Ok(v) => match v.parse::<IpAddr>() {
                Ok(ip) if !ip.is_unspecified() && !ip.is_multicast() => Some(ip.to_canonical()),
                _ => {
                    eprintln!("Invalid trusted proxy IP");
                    return ExitCode::from(2);
                }
            },
            _ => return ExitCode::from(2),
        };
        let client = match history::Client::new() {
            Ok(c) => c,
            Err(_) => return ExitCode::FAILURE,
        };
        server::app(Some(client), proxy)
    };
    let listener = match tokio::net::TcpListener::bind(address).await {
        Ok(l) => l,
        Err(_) => {
            eprintln!("Listener unavailable");
            return ExitCode::FAILURE;
        }
    };
    let result = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await;
    if result.is_ok() {
        ExitCode::SUCCESS
    } else {
        eprintln!("Server stopped unexpectedly");
        ExitCode::FAILURE
    }
}
async fn shutdown_signal() {
    #[cfg(unix)]
    {
        let mut terminate =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                .expect("Failed to install SIGTERM handler");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {},
            _ = terminate.recv() => {},
        }
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}
async fn healthcheck() -> ExitCode {
    let Ok(mut address) = env::var("MEMETRAIL_BIND")
        .unwrap_or_else(|_| "0.0.0.0:3000".into())
        .parse::<SocketAddr>()
    else {
        return ExitCode::from(2);
    };
    if address.ip().is_unspecified() {
        address.set_ip(IpAddr::from([127, 0, 0, 1]))
    }
    let result = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(3))
        .build()
        .unwrap()
        .get(format!("http://{address}/v1/health"))
        .send()
        .await;
    if result.is_ok_and(|r| r.status().is_success()) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
