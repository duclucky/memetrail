# Release testing — MemeTrail
This is the procedure for a new release, not a claim that every gate has passed.
Run builds, browsers and retained evidence on the authorized server. Keep outputs
outside the repository. Never substitute fixtures for a live-data result.

## Release record and verdicts
Record commit, image digest, binary hash, app/reader/gateway/database identities,
toolchain, start/end UTC, input queries, checks and actual exit codes.
Use PASS, FAIL, BLOCKED, NOT_RUN and NOT_ELIGIBLE separately. HTTP200 alone is
not semantic success. No event in returned observations is NOT_ELIGIBLE for an
event check, not a manufactured event or a verification pass.

A prior image's tests can support unchanged code, with their exact scope stated.
They cannot establish a new deployment's uptime or a new image's 24-hour result.

## Gate A — offline and configuration
Run from the checked-in source with its pinned Rust toolchain and Cargo.lock:

~~~sh
cargo fmt --all -- --check
cargo test --locked --offline --all-targets
cargo clippy --locked --offline --all-targets -- -D warnings
cargo build --locked --offline --release
FOCUS_MODULE="$PWD/rust/src/assets/focus.mjs" node --test tests/focus-state.cjs
~~~

Offline requires an already populated dependency cache. Missing cache/tooling is
BLOCKED, not PASS; inspect before installing. For r63's current code baseline,
92 default Rust cases and 9 Node cases passed; 15 opt-in cases remained ignored.
Run optional HTTP/SQL fixtures only with their explicit isolated dependencies.
Never point fixture tests or schema initialization at the product quota database.

Validate Compose with its private runtime file using config --quiet.
App may use optional MEMETRAIL_APP_IMAGE; its fallback is MEMETRAIL_IMAGE.
Verify that a web-only rollout does not change reader/gateway/database identities,
private files, durable quota/cooldown counters or Solana Mainnet configuration.
Check rollback image availability before changing the serving app.

## Gate B — pages, animation and accessibility
Install/locate Playwright and its browsers in the QA environment, not the product
runtime. tests/pages.cjs uses the operator's BASE_URL origin and TEST_OUTPUT.
It calls only Home, start forms, History and Docs; it makes no market lookup.

~~~sh
BASE_URL=http://127.0.0.1:38110 \
TEST_OUTPUT=/absolute/verification/r63-pages \
ENGINE=chromium WIDTH=1440 node tests/pages.cjs
~~~

If Playwright is outside the checkout, set NODE_PATH to its node_modules directory.
Repeat for chromium/firefox/webkit at1440 and390px, with an actual60-second HTTP
rate-window gap between profiles sharing an IP. Do not spoof IPs or raise limits.

Required: real URL navigation; one clear purpose per feature page; keyboard skip
link; mobile menu; no horizontal overflow or JS errors; readable Docs/start forms
without JS; local history clear/error handling. Only Home loads the renderer.
WebGL phase advances with both normal and reduced system-motion preferences.\nIt pauses offscreen/background and resumes on return. No visible hero motion\ncontrol is present. The CSS fallback also moves with either preference.
An unavailable WebGL implementation must show a usable fallback.
Software-renderer frame counts do not establish a consumer-GPU FPS guarantee.

Run axe against Home, start forms, History and Docs at both widths. Inspect
screenshots and keyboard flow manually; zero automated violations is not a
complete accessibility certification. Check genuine storage denial and no-JS
positive report forms separately; do not claim those from an empty-page check.

## Gate C — bounded real-data acceptance
Predeclare an attempt budget and read durable counters before/after each group.
Use the shared serving reader, not direct provider/RPC bypasses. Keep8000 shared
attempts/day,250/minute,10% monthly reserve and actual entitlement safeguards.
Do not clear cooldowns, caches or counters to make tests pass.

Prepare LIVE_CASES_FILE outside source from actual Solana-scoped discovery.
It contains query references only:
- desktop.query: mint, optional pool, endUtc, integer hours, network=solana.
  Choose a real source-math event and at least three discovered pools.
- mobile.query: another actual mint/window.
- mobile.singlePoolQuery: a genuinely returned one-pool catalog with an observed
  sparse/empty window; if unavailable record NOT_ELIGIBLE, not synthetic data.

~~~sh
BASE_URL=http://127.0.0.1:38110 \
TEST_OUTPUT=/absolute/verification/r63-live \
LIVE_CASES_FILE=/absolute/private/actual-query-cases.json \
WIDTH=1440 node tests/live-investigation.cjs
~~~

Repeat WIDTH=390 after the real rate window. The desktop uses Chromium; mobile
uses WebKit. Cases are operator-supplied actual queries, never bundled live mocks.
The harness checks exact-mint Discovery/search, report identity, actual derived
download hash, share binding, device-history reopening, source calculation,
event-neighbourhood/pinned timestamp, three-pool comparison and pool switching.
Mobile covers the second mint, one-pool explanation and explicit empty coverage.

Complete the acceptance matrix beyond these two journeys:
| Case | Required evidence |
|---|---|
| Diversity | At least three distinct actual mints;1/3/7/13/24h; recent and historical windows |
| Pools | Two and three distinct pools; identical visible UTC/USD window; separate coverage |
| Sparse source | Missing hours stay gaps; unusable baseline stays unevaluated |
| Integrity | Typed report hash plus event ID, mint, pool and exact input binding |
| Eligible trade | Finalized Mainnet context; inspect every check, not just overall status |
| Mainnet limits | USD valuation, swap attribution and trader identity remain unverified |
| REST/MCP | Same query/result identity through the official SDK; auth and isError checked |
| Expiry |409 changed/expired report; no hidden source refetch during verification |
| Negative inputs |400 invalid network/mint/hour/future/duplicate pool; no provider attempts |
| Quota/source failure | Genuine429/503 recovery; inputs retained; no fixture substitution |
| Warm lookup | Same immutable report hash; observed provider delta recorded |

Fixtures test deterministic failure handling; label them fixtures, not live faults.
A missing eligible trade is NOT_ELIGIBLE and blocks a gate requiring that check.
Do not retry source mismatches until green without retaining and investigating
the first failure. Capture diagnostic metadata before assertion: status, binding,
check states, latency and references. Do not store raw provider/RPC/transfers.

## Gate D — new version's finite24-hour qualification
This requires its own newly authorized run, directory and immutable start/image
baseline. Never reset, replay or relabel an earlier stopped run. The r62 run
stopped early for owner-requested r63 deployment; it is not24-hour PASS.
Creating this procedure does not start a new worker.

Freeze the actual mixed-role deployment identities, including unchanged older
reader/gateway images. A worker expecting one common image for every role is
incorrect for a web-only release. Verify runner self-hash and an append-only
hash-chained journal. Preserve the initial quota prefix and all old evidence.

Acceptance requires all of:
- Actual elapsed time>=86400 seconds from the recorded immutable start.
-48 completed journeys at least1800 seconds apart, rotating actual case references.
- At least270 monitor samples, nominally every300 seconds.
- Zero journey, monitor and bounded-sample latency failures.
- At least one eligible context verification and one eligible pool comparison.
- Unchanged release/worker identities, quota prefix, limits and evidence chain.
- Cold report<30s, warm lookup<500ms, event verification<15s and comparison<30s.
  These are finite-sample thresholds, not a public availability/performance SLA.
-400 conservative shared attempts maximum with50 untouched headroom; reserve a
  full operation before each group. User/other traffic counts conservatively.

Investigate unavailable/context_mismatch/binding/latency failures immediately.
A generic RPC error alone does not prove429, timeout or a specific cause.
Operator stop, identity change, exhaustion or interruption is recorded explicitly;
no automatic replacement run. A service healthy for24h alone cannot pass.
Do not deploy/restart during this new qualification without closing its evidence.

## Gate E — serving acceptance and publication
Confirm the public branch commit, exact changed source, serving image and real
routes. Verify private paths404, security headers, local assets and absence of
known credentials. Publish only the reviewed code/docs/tests, never runtime.env,
private evidence, raw data, artifacts or integration tokens.
Keep rollback web-only and preserve shared counters. Record which gates actually
ran, skipped cases and residual limitations. A smoke pass is not product-wide DoD.


## Shared-header regression
Run the configurable harness against an isolated candidate:

~~~sh
BASE_URL=http://localhost:3000/ TEST_OUTPUT=/tmp/header-acceptance \
ENGINE=chromium WIDTH=1258 node tests/header.cjs
~~~

Repeat with Firefox/WebKit and WIDTH=390. It checks six feature routes, a single
shared header, matching geometry, logo/menu order, active links, mobile navigation
and no-JS headers. Optional HEADER_CASES is a private JSON file with story and
compare URL paths including validated source inputs; it enables pinned-window
links, event inspector, Share/Export and positive no-JS report checks.
HEADER_REPLAY optionally maps these paths to previously captured HTML response
files. Report this as captured-source UI replay, not repeated fresh live requests.
Use a loopback origin for intercepted documents to retain the browser's secure
local-context resource policy; do not disable browser security.
