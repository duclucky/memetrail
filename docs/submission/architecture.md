# MemeTrail — architecture for reviewers

The application and private API/MCP gateway use Rust. The browser uses vanilla JavaScript, CSS and SVG; a locally pinned Three.js scene decorates the landing page. The decorative animation is not live market data.

```mermaid
flowchart LR
    U[Researcher] --> B[Browser UI]
    B --> A[Rust app]
    C[Owner-controlled AI client] --> G[Private Rust REST / MCP gateway]
    A --> R[Private Rust reader]
    G --> R
    R --> CG[CoinGecko Solana market observations]
    R --> RPC[Read-only Solana Mainnet RPC]
    R --> Q[(PostgreSQL quota and cooldown metadata)]
    B --> L[Bounded local lookup references]
```

## Shared processing

The website and gateway use the same JSON route factory and analysis functions. The gateway adds access control and the official rmcp3.12.1 Streamable HTTP transport. It does not implement a second analytics engine or make independent CoinGecko requests.

The reader validates network, mint, pool identity, price mint, closed UTC windows and returned coverage. It queries Solana-scoped CoinGecko discovery, pools, OHLCV and trade history. The global /key request is only an entitlement check. RPC genesis is checked against Mainnet before the reader serves; per-event checks use finalized transaction evidence.

A deterministic report hash and event identity bind verification to the cached observations. Verification does not silently replace an expired report with fresh market data. Source calculation, transaction context, token amounts and unverified pricing/swap attribution remain separate fields.

## Bounded resources and storage

Market windows are cached in RAM, with32entries and a five-minute lifetime. Discovery and RPC evidence use their own bounded caches. PostgreSQL stores request-accounting and cooldown metadata, not a market-data archive or user accounts. Browser history stores at most20lookup references and can be cleared.

The existing shared CoinGecko budget is8000requests/day,250/minute and a10%monthly reserve; actual entitlement can tighten it. Per-client gateway limits are60HTTP requests/minute, six data actions/minute shared across REST and MCP, two active actions and eight ingress requests. MCP bodies are limited to64KiB and a10-second read deadline. Provider attempts already reserved remain conservatively counted after cancellation.

## Isolation and credentials

The app holds no CoinGecko/RPC/database credentials. The reader alone holds them. The gateway holds a permission-restricted configuration of integration-token hashes; the website has no account or login flow. Gateway access is private static Bearer authentication, not an OAuth2.1 compliance claim.

Current host ports bind to loopback only: app38110 and gateway38112. The reader and quota database remain inside the Docker network. Runtime containers are nonroot/read-only with bounded CPU/RAM and dropped capabilities. The gateway's supported MCP versions were tested with official SDK clients; see [M20 acceptance](../STATUS.md).

There is no signing, broadcasting, custody, trading, wallet connection, email, billing or external notification service. No provider endpoint or RPC URL can be supplied by an end user.

## Reproduction and honest limits

Pinned Rust1.98, Cargo.lock, .env.example and Compose are in source; private credential files must be supplied by the operator. A reviewer needs authorized data access and Mainnet RPC. Never publish real keys, gateway tokens or private runtime files.

The UI servesr65; reader/private gateway retain the testedr62 core.
Public HTTPS reaches only web through a dedicated Cloudflare Tunnel.
Gateway, reader, RPC credentials and quota database remain private.
M41 rechecks submission-facing behavior. The owner accepted17h53m of operational
evidence; no completed24-hour or uptime SLA claim is made.
GitHub/public app exist; video link publication remains pending.
