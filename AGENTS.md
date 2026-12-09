# MemeTrail contributor instructions

Read README.md, docs/STATUS.md and docs/SETUP.md before changing behavior.
Preserve existing work and verify claims with relevant tests.

Solana Mainnet only. CoinGecko is the market discovery/history source; RPC is
read-only and must pass Mainnet genesis validation. No signing, broadcasting,
custody, trading, wallet connection, account system or payment system.

Keep missing, stale, unsupported, modeled, fixture and observed data distinct.
Never infer causality, trader identity, safety ratings or price forecasts.
Keep reportHash/eventId binding, exact decimal validation and separate pool coverage.
Fixtures never replace live responses. Use official docs for external API changes.

Only the private reader holds provider/RPC/database credentials. Never commit
secrets, private operator records or raw provider-data archives. Preserve durable
quota/cooldown counters. Tests requiring a database use an isolated disposable DB.
Publishing code does not authorize public API hosting, data redistribution,
paid services or contest submission. Run relevant checks and record actual results.
