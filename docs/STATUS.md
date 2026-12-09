# Verification status — shared header and default hero motion
The public source includes the reviewed r65 UI candidate: one shared header for
feature pages, reports and no-JS reports; identical logo, desktop navigation on
the right, mobile Menu and active links. Share/Export sit outside the header.
The decorative Home core moves even when system motion effects are disabled,
without a visible Play/Pause control, and still pauses offscreen/background.

## Executed candidate checks
92 Rust tests and9 Node focus tests PASS;15 optional Rust tests ignored.
Formatting, strict Clippy and locked offline release build PASS.
The shared-header regression reproduced the old Discover mismatch, then passed
Chromium/Firefox/WebKit at1258/390px:8 routes/profile and positive no-JS reports,
active links, mobile menu, event modal focus/inert, pinned comparison window and
Share/Export.8 actual serving responses (including a source investigation and
two-pool report) were captured once; the browser matrix replayed those HTML
documents with actual candidate assets. These are not48 fresh provider lookups.
Three axe audits found zero reported WCAG violations; this is not complete
accessibility certification. Desktop/mobile screenshots were reviewed.
All6 motion profiles and12 preference cases PASS, including fallback behavior.
The initial replay-harness failure was Chromium's local-address resource policy;
it was retained and fixed by testing the actual loopback origin, without disabling
browser security or changing product code to hide the failure.

## Deployment and qualification
The reviewed UI is available in the owner's private preview. The main r63 app
remains frozen during its independently tracked24-hour qualification.
R65 is not claimed to have passed24 hours or to be deployed to that main role.
Reader, gateway, database, quota and provider/analysis/hash contracts are unchanged.
No new paid service, transaction, quota reset or contest submission.

## Prior r63 evidence
# Verification status — r63
The r63 source included separate feature pages, an animated Home core,
server-rendered Docs and configurable browser acceptance harnesses.
Provider/analysis/hash/SDK contracts and dependency manifests remain unchanged.
See [release testing](RELEASE_TESTING.md) for the required process.

## Executed results
Before rollout, the r63 code passed92 default Rust cases,9 Node focus-state
cases, formatting, strict Clippy and a locked offline release build.15 opt-in
live/fixture tests were ignored in that run, not counted as passes.
The candidate passed Chromium/Firefox/WebKit at1440/390px and12 automated axe
audits with zero reported violations. This is not full accessibility certification.

After web rollout, the actual serving app passed Chromium1440/WebKit390 static
page, navigation, no-JS Docs/start-form and animation checks. Two real-data
browser journeys passed: exact-mint Discovery/search, investigation, share/export
binding, device-history reopen, source calculation, pinned event time, three-pool
comparison/pool switching, plus a second mint and single-pool/empty-coverage state.
A separate actual finalized Mainnet trade-context check passed with exact
mint/pool/event/report binding and an independent typed Rust report-hash check.
USD valuation, swap attribution and trader identity remain unverified.

The renderer is decorative. Software-GPU frame checks do not establish30/60FPS.
Browser harness failures from an HSTS-upgraded internal host and a selector also
matching a hidden heading were retained and corrected; no product behavior or
security/quota limit was relaxed to pass them.

The deployment advanced the web app only. The existing reader, agent gateway and
quota database retained their identities/configuration. Actual provider access
and quotas are enforced by the shared reader. No counter reset or new paid plan.

##24-hour qualification
The earlier r62 run was stopped by the owner for immediate r63 deployment after
approximately3h28m,7journeys and42monitors. Its worker records STOPPED_FAIL with
operator_stop; zero journey/monitor/latency failures had been observed. This is
not a24-hour PASS and does not qualify r63. The old evidence remains preserved.
A historical generic Mainnet-check failure's exact cause remains UNKNOWN;
later successes do not retroactively explain it.

A separate24-hour r63 qualification has NOT_STARTED. Its procedure is documented,
including immutable mixed-role image identities,48journeys,>=270monitors,
>=86400seconds, zero failures and eligible context/comparison evidence.
Creating the procedure and passing serving smoke checks do not establish uptime.

## Scope of publication
These are observed private-deployment checks, not a clean independent installation
with another operator's provider grant. Public source does not provide a public
market-data/MCP service or redistribution entitlement. Contest submission and
product-wide Definition of Done are not claimed. The earlier recorded demo shows
r62 and does not yet demonstrate the r63 navigation.
Credentials, private infrastructure, raw provider-data archives and operational
evidence are excluded from this repository.
