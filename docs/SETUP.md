# Operator setup: private files and process separation

Use a fresh, separately named deployment for a new operator. Never reinitialize
the running owner's database, copy its credentials or create a second quota
ledger to bypass limits for the same provider key. Existing deployments retain
their quota volume and central reader. This guide is not a credential installer.

## Prerequisites

- Rust1.98.0 and the checked-in Cargo.lock, or Docker/Compose to build/run.
- PostgreSQL16. Only quota metadata is persisted.
- Your own CoinGecko Pro/hackathon grant supporting the implemented Solana
  onchain history/trades endpoints.
- A read-only Solana Mainnet HTTPS RPC supporting genesis and transaction reads.
  Startup verifies Mainnet genesis and fails closed for an alternate cluster.
- A private directory outside source and free loopback ports.

The checked-in .env.example is a reference for field names, not one combined app
configuration. Never copy provider/RPC/database secrets into an app .env file.
The binary supports dotenv for operator use, so process separation matters.

## Required private files

| File | Contents | Used by |
|---|---|---|
| db.env | POSTGRES_USER=memetrail_schema, POSTGRES_DB=memetrail, generated POSTGRES_PASSWORD | PostgreSQL only |
| history.env | DATABASE_URL for history role, COINGECKO_PRO_API_KEY, SOLANA_RPC_URL, CG limits | Reader only |
| runtime.env | MEMETRAIL_PRIVATE absolute directory, MEMETRAIL_IMAGE, MEMETRAIL_AGENT_IMAGE, MEMETRAIL_PORT | Compose interpolation |
| agent-access.json | Optional integration IDs and SHA256 token digests, allowedHosts | Private agent only |
| Client secret store | Optional original random64hex integration token | Client only |

Files containing credentials stay0600 outside source. agent-access.json is
0400, owned byUID/GID65532 so the nonroot container can read it. Do not print
docker inspect Env, docker compose config output, shell tracing or HTTP debug.
Use docker compose config --quiet for validation.

history.env includes CG_DAILY_LIMIT=8000, CG_HISTORY_DAILY_LIMIT=8000,
CG_RPM_LIMIT=250 and CG_RESERVE_PERCENT=10. The history and total limits share
one budget; entitlement can tighten it. URL-encode database passwords when
constructing DATABASE_URL. Do not invent a provider key or use fixtures in live mode.

## Fresh database role

Compose mounts sql/001_quota.sql into PostgreSQL's initialization directory.
It creates tables on an empty volume only; it does not create the reader login
or assign its password. The private operator must provision that role separately.

Store the following schema pattern in a private admin SQL file, replacing the
password placeholder with a generated hex secret. Feed it to psql over stdin
without SQL echo; never commit the populated file or place its secret in argv.

~~~sql
CREATE ROLE memetrail_history LOGIN PASSWORD '<generated-hex-password>';
REVOKE TEMPORARY ON DATABASE memetrail FROM PUBLIC;
REVOKE CREATE ON SCHEMA public FROM PUBLIC;
GRANT CONNECT ON DATABASE memetrail TO memetrail_history;
GRANT USAGE ON SCHEMA public TO memetrail_history;
GRANT SELECT, INSERT, UPDATE
  ON quota_attempts, quota_usage, provider_cooldowns TO memetrail_history;
~~~

Do not grant DELETE, TRUNCATE, schema creation, ownership or superuser to the
history role. The web app and agent gateway receive no database credential.
Verify table ownership, permissions and the reader connection before proceeding.

## Build and start

Build from source, for example docker build -t memetrail:local .
Set both image variables in private runtime.env to the actual built tag.
MEMETRAIL_PORT controls the web loopback binding; choose a free port.
Example runtime.env interpolation fields, outside source:
~~~dotenv
MEMETRAIL_PRIVATE=/absolute/private/memetrail
MEMETRAIL_IMAGE=memetrail:local
MEMETRAIL_APP_IMAGE=memetrail:local
MEMETRAIL_AGENT_IMAGE=memetrail:local
MEMETRAIL_PORT=38110
MEMETRAIL_TRUSTED_PROXY_IP=
~~~
Leave proxy trust empty for direct loopback access. For an owned proxy, pin only
its exact containerIP with the connector network address. Never trust arbitrary
forwarded headers. The production tunnel is not needed for a private judge install.

Start database first, provision its history role, then start history and app.
A representative command structure is:

~~~sh
docker compose --project-name memetrail-dev --env-file /absolute/private/runtime.env config --quiet
docker compose --project-name memetrail-dev --env-file /absolute/private/runtime.env up -d database
# Provision private admin SQL via stdin; verify role and schema.
docker compose --project-name memetrail-dev --env-file /absolute/private/runtime.env up -d history app
~~~

On a new project the DB container is memetrail-dev-database-1. Use its private
admin role for the one-time SQL, not the application's limited history role.
Never apply the example role creation to an existing production database.

The app serves pages, /v1/health and /v1/openapi.json. Check actual Mainnet reports
and their coverage with a bounded request budget; health alone is not live acceptance.
A reader without a valid key/RPC/database must fail, not return demonstration data.

## Optional private agent

Generate a unique random64hex token for each integration; store the plaintext
only in its client's secret store. Store SHA256 of that exact UTF-8 token in
agent-access.json. The JSON shape is:

~~~json
{
  "clients": [{"id": "owner", "sha256": "<64-lowercase-hex-sha256>"}],
  "allowedHosts": ["127.0.0.1:38112", "localhost:38112", "127.0.0.1:3002"]
}
~~~

The placeholder is intentionally invalid until configured. Add only the exact
internal host:port authorities actually needed by clients. Do not allow arbitrary
hosts or browser origins. The current Compose agents profile binds38112; use an
explicit operator override for a different deployment's free port and matching
allowlist. Do not collide with a running service.

Start only the agent service with --profile agents and --no-deps once the reader
is healthy. It reads the hash file, not provider keys. Check401 without a token,
then authenticated schema discovery and an actual report-bound tool sequence.
Token changes require replacing the private hash file and recreating agent.

See [API/MCP guide](agent-api-guide.md) and
[client quickstart](guides/agent-quickstart.md). This is owner-private static
Bearer access; public OAuth/distribution is a separate deployment decision.

## What has and has not been rehearsed

The existing private deployment, actual API/MCP journeys, model-selected tool
calls and role-separated runtime are verified in the M20/M21 evidence records.
A fresh judge-owned provider grant has not been exercised. Build/config and
isolated database fixtures are distinct from that claim. The public app needs
no judge credential; a new reader needs its own authorized grant/MainnetRPC.
Never copy the owner's key into a second quota ledger.
