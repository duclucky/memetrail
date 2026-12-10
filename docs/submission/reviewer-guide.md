# Five-minute reviewer guide
Start at[the public app](https://memetrail.online/). No account, wallet or API key
is required for the hosted website. Browser requests use actual source data.
The animated Home core is decorative; it is not a market feed.

## Investigation
1. Open[the SATINU historical investigation](https://memetrail.online/stories?network=solana&mint=wjtfbqJa2fGybxjmL7gqft2fW8S7mBRnx6aXDNTpump&pool=EqPDoXhYAgtupSPYUXnGxWyiGNKH1ZiFCVqCDJvQjH9k&endUtc=2026-12-08T01%3A00&hours=24).
   Confirm the exact mint, selected pool and24closedUTC hours ending08Dec01:00.
2. Read coverage first. The10Dec capture returned21/24hours. Missing hours stay
   gaps; trade buy/sell totals describe only the returned sample.
3. Open a volume event. Inspect its12-hour baseline and run the source calculation.
   The result binds the event to the cached report hash; it does not prove a cause.
4. Investigate around that event, then choose7hours. Compare2–3returned pools.
   Keep the timestamp while inspecting another pool; compare coverage separately.
5. Share a lookup reference or export derived findings. Shared links refetch and
   may show changed-source warnings. History remains on this device.

## Mainnet evidence
Open[the separate SPCX transaction example](https://memetrail.online/stories?network=solana&mint=SPCXxcqXj6e5dJDVNovHN8744zkbhM2bYudU45BimGb&pool=FjuBy7jjf9DXj9d3R7cHpvcnoFW2iQxf7F7P3vqx4Jza&endUtc=2026-12-08T01%3A00&hours=6).
It is a Solana-token technical example, not a verified memecoin classification.
Choose a large reported trade and run its event check. Inspect every field:
finalized status/time/mint/pool/amount context is distinct from USD valuation,
swap attribution and trader identity, which remain unverified.
The10Dec recording obtained context_checked; that is scoped evidence,
not a guarantee that every source-reported trade will match.

## Recovery
A report expires after5minutes in the bounded RAM cache. If checking returns409,
reload and select the event again; verification does not silently fetch a new report.
Provider/RPC failure,429,missing observations or no eligible event stay explicit.
A token's source catalog is firstpage<=20pools; it is not all-market coverage.
The reference dates remain within the180-day history range at submission.

## Architecture and reproduction
[Setup](../SETUP.md),[architecture](architecture.md),[test scope](../STATUS.md).
Rust web/reader/private MCP,vanillaJS/CSS/SVG,locally pinned decorativeThree.js,
PostgreSQL quota/cooldown metadata. The optional MCP gateway stays private.
The hosted app does not require an operator grant; a new independent installation
does. Never put source-provider credentials in the web app or repository.
