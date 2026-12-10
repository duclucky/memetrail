# MemeTrail

Investigate observed Solana token moves, compare pools and trace each event to
its evidence. CoinGecko supplies market discovery and history; read-only Solana
Mainnet RPC checks transaction context.

No account, wallet connection, signing, custody or trading.

**[Open MemeTrail](https://memetrail.online/) · [Docs](https://memetrail.online/docs) · [Reviewer guide](docs/submission/reviewer-guide.md)**

For Solana researchers and market writers: investigate a move in one pool,
compare source coverage and check a reported event without inventing a cause.

## Actual application screenshots
![Animated landing](docs/media/memetrail-home.jpg)
![Historical report and hourly coverage](docs/media/memetrail-investigate.jpg)
![Same-window pool comparison](docs/media/memetrail-compare.jpg)
![Mainnet context and unverified fields](docs/media/memetrail-mainnet.jpg)

Real r65 application captured10Dec2026. Historical CoinGecko observations;
read-only Solana Mainnet evidence. SPCX is a separate technical example,
not a verified memecoin label. Exact references are in the reviewer guide.


## Feature pages
The web UI uses separate routes: Home (/), Discover (/discover),
Investigate (/stories), Compare (/compare), History (/history) and Docs (/docs).
Home retains the decorative animated core; the renderer is not loaded by tools.\nThe core moves by default even with system motion effects off, without a visible\nPlay/Pause control. It still pauses while offscreen or in a background tab.\nAll pages use the same logo, right-aligned desktop navigation and mobile Menu.
Docs includes first use, event methodology, data limits and private API/MCP guides.
Start forms and Docs work without JavaScript; device history remains local.

See the [release testing procedure](docs/RELEASE_TESTING.md) for required gates,
portable browser commands and the separate24-hour qualification criteria.

## Investigate a move

1. Search by token name, symbol or exact Solana mint; match the full mint.
2. Choose 1–24 closed UTC hours within the preceding 180 days.
3. Read price/activity events alongside candle coverage and bounded trade samples.
4. Compare 2–3 discovered pools in the same window, keeping coverage separate.
5. Inspect source calculations or eligible finalized Mainnet transaction context.
6. Pin an event, explore its 3/7/13-hour neighbourhood, switch pools without losing
   the timestamp, and share or export derived findings.

Discovery examines the provider's first page, up to 20 pools. Names, rankings and
metadata do not establish memecoin classification, legitimacy or safety.
Missing candles remain gaps. Trade samples cover at most two pages/200 trades.
Pool reports are separate observations, not an atomic token-wide snapshot.

[Vietnamese user guide](docs/guides/first-investigation.md) ·
[Setup](docs/SETUP.md) · [API/MCP guide](docs/agent-api-guide.md) ·
[Agent quickstart](docs/guides/agent-quickstart.md) · [Verification status](docs/STATUS.md)

## Evidence, not predictions

- Price events: absolute hourly open-to-close change of at least 10%.
- Volume spikes: at least 3× the median of 12 preceding consecutive positive
  hourly volumes. An incomplete baseline remains unevaluated.
- Large reported trades: at least USD 10,000 within the returned bounded sample.
- Verification binds eventId and reportHash to the exact cached report.
  Source calculations and Mainnet transaction context are separate checks.
- USD valuation, program-specific swap/vault attribution and trader identity
  remain explicitly unverified. Context checks do not establish causality.
- Exact decimal inputs are separate from display rounding. Nothing is an
  executable fill, safety rating, trading recommendation or price forecast.

Browser history keeps at most 20 lookup references locally and can be cleared.
Shared links refetch observations. Exports contain derived findings, coverage
and references, rather than bulk raw candles/trades. A fresh fetch is not a
live price. Expired verification reports return 409 and require reloading.

## Architecture

| Component | Responsibility | Credentials/storage |
|---|---|---|
| Browser | Vanilla JS/CSS/SVG; local Geist fonts and decorative Three.js hero | No provider keys; local references only |
| Rust web app | Pages, reports, summaries and JSON APIs | No provider/RPC/database credentials |
| Optional Rust agent gateway | Authenticated REST and four MCP tools | Hashed integration tokens only |
| Private Rust history reader | CoinGecko validation/cache, Mainnet RPC, shared quota | Provider/RPC/database credentials |
| PostgreSQL 16 | Durable quota attempts, usage and cooldowns | No account or market-data archive |

All market requests are Solana scoped; /key is entitlement-only. The reader
validates Mainnet genesis. Users cannot supply upstream endpoints.
The animated hero is decorative and never represents live market observations;
the decorative core plays by default even with system motion effects disabled.\nIt pauses offscreen/background and has a WebGL fallback; there is no Play/Pause control.\nAll feature and report routes share the same desktop header and mobile Menu.

## Run your own instance

Requirements: pinned Rust 1.98.0 or Docker, Docker Compose, PostgreSQL 16, your
own compatible CoinGecko Pro grant and a read-only Solana Mainnet HTTPS RPC.

Clone this repository and follow [the role-separated setup](docs/SETUP.md).
The guide covers secret files outside source, limited database permissions,
image build, loopback bindings and optional agent configuration.
[.env.example](.env.example) lists fields; it is not a combined configuration
to copy into the web app. Missing credentials block live results; fixtures
never substitute for live data.

~~~sh
git clone https://github.com/duclucky/memetrail.git
cd memetrail
docker build -t memetrail:local .
~~~

Compose is deliberately loopback-bound. This source publication does not
provide a hosted demo or a public market-data/MCP service.

## Develop and test

~~~sh
cargo fmt --all -- --check
cargo test --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo build --release --locked -j2 --bin memetrail
FOCUS_MODULE="$PWD/rust/src/assets/focus.mjs" node --test tests/focus-state.cjs
~~~

Default Rust tests run offline and leave opt-in tests ignored. Database/HTTP
fixtures and the separately authorized live entitlement check have distinct
requirements; see [testing](docs/TESTING.md). Do not run all ignored tests against
a production database. Browser tests require separately installed Playwright
and live backend configuration; no Node dependency is needed to serve the app.

## Agent API and MCP

| REST GET | MCP tool |
|---|---|
| /v1/discovery | discover_token |
| /v1/stories/window | investigate_token |
| /v1/stories/compare | compare_pools |
| /v1/stories/verify | verify_event |

OpenAPI: /v1/openapi.json. Optional private Streamable HTTP MCP: /mcp.
Official rmcp 3.12.1 is pinned. Integration Bearer tokens stay in client secret
stores; only their hashes are configured in the gateway. No public OAuth claim.

Use endUtc as YYYY-MM-DDTHH:MM (minute 00, UTC, no seconds/Z/offset), integer
hours, and source-returned mint/pool/event/hash references.
Read MCP isError, coverage and individual check states even after HTTP 200.
Each client shares 6 data actions/minute, 60 HTTP requests/minute and 2 active
data actions across REST/MCP. Provider attempts share 8,000/day, 250/minute and
a 10% monthly reserve; actual entitlement can tighten limits. Counters survive
restarts. Never bypass quotas by changing transports, tokens or database ledgers.

## How CoinGecko API is used
Solana discovery, hourly OHLCV and bounded trades drive the timeline,
12-hour volume baseline, coverage and comparison. CoinGecko is the observation
source. Reports retain source hashes and collection times; shared quotas and
cooldowns survive restarts. [Powered by CoinGecko API](https://www.coingecko.com/en/api/).

## How Solana is used
Startup verifies Mainnet genesis. Checks read finalized transaction status,
time, mint/pool context and supported SPL/Token2022 transfer amounts.
Source calculations are separate. USD valuation, specific swap attribution
and trader identity remain unverified. No wallet/signing is needed.

## Built during Long Tail
The owner confirms no part of MemeTrail pre-existed01Dec2026.
The standalone product, investigation timeline, event-centred navigation,
multi-pool comparison, Mainnet checks, private MCP integration, feature pages
and hosted website were developed during the event window.
This is the entrant's attestation, not independent authorship certification.
Entrant:[@0xducky1st](https://x.com/0xducky1st).
Recommended single track:Analytics, Data & Media.

## Verification and known limits
See [current verification](docs/STATUS.md). The owner accepted17h53m of operational
evidence; this is not completed24-hour qualification or an uptime SLA.
Missing source observations, changed reports and provider/RPC failures stay explicit.
Complimentary provider access ends31Dec2026; operation afterward requires
authorized access. No overage or replacement paid plan is enabled.
[Submission fields](docs/submission/submission-draft.md).

## Data and licensing

[Data provided by CoinGecko](https://www.coingecko.com/en/api).
Solana Mainnet supplies transaction context. Operators must use their own
authorized provider access and comply with applicable data terms.

MemeTrail is a noncommercial investigation project. No project-wide software
license has been selected; public source visibility alone is not a license
grant. Bundled third-party components retain their own licenses; see
[third-party notices](THIRD_PARTY_NOTICES.md) and [licenses](licenses/).
