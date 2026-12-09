# Verification status

This public snapshot contains the r62 product source. Production Rust, browser
assets, examples, tests, SQL, pinned manifests and build inputs match the
qualified r62 release inputs byte for byte. Public-facing documentation and
ignore rules have been prepared separately from private operational records.

Before publication, r62 passed 88 default Rust tests and 15 separately executed
opt-in tests (14 isolated fixtures and one authorized actual entitlement check),
9 Node focus-state tests, formatting, strict Clippy and release builds.
Candidate and served real-data journeys were exercised with Chromium, Firefox
and WebKit at desktop/mobile sizes, including 1/3/7/13/24-hour windows, pool
comparison recovery, pinned-event navigation and JavaScript-disabled lookup.
Official SDK probes passed the current and legacy tested MCP protocol versions.

These are observed private-deployment results, not an independent installation
or public-service guarantee. A fresh installation with another operator's
provider grant has not completed live acceptance.

A finite 24-hour r62 soak began 09 December 2026 at 00:36:26 UTC and is scheduled
to finish no earlier than 10 December 2026 at 00:36:26 UTC. It is IN_PROGRESS,
not a 24-hour PASS. An earlier generic Mainnet-verification failure remains
historically unexplained; subsequent checks passed and diagnostic metadata is
being captured without hiding the earlier failure.

Public source availability is separate from a hosted demo, publicly accessible
API/MCP service, provider redistribution rights and contest submission readiness.
Operational evidence, credentials and private infrastructure details are excluded.

## Public export check — 09 December 2026

The sanitized export was tested again on the VPS: 88 default Rust tests passed,
15 opt-in tests remained ignored, all examples compiled and 9 Node focus-state
tests passed. No live requests were made for publication. Source parity and
secret scans passed. A fresh formatting rerun was unavailable in the stock offline
build image because rustfmt was not installed there; formatting and Clippy had
passed on the unchanged r62 inputs before this export.
