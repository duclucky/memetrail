# Testing

Use the checked-in Rust toolchain and Cargo.lock. Start with the offline suite
and commands in README.md. Ignored tests are not counted as passes.

The opt-in cases are defined in rust/src/market/operational_tests.rs and the
provider authorization tests. Inspect each test's required environment first.
SQL fixtures require a separately named disposable PostgreSQL database with
temporary-table permissions; never use an existing production quota database.
HTTP fault fixtures use loopback servers and do not prove live provider behavior.
The actual entitlement test consumes a tracked /key request and requires explicit
operator authorization and private credentials. Never run all ignored tests
indiscriminately or place credentials in command arguments.

The standalone Node focus test reads FOCUS_MODULE; set it to the absolute path
of rust/src/assets/focus.mjs as shown in README.md. It needs no npm install.

Other tests/*.cjs files are browser/integration harnesses, not the startup path.
They require Playwright and fixture/backend inputs indicated at each script's
top. Their original QA-container paths must be mounted or configured for your
own environment. Use isolated harness output directories and bounded provider
budgets. A successful fixture test cannot be relabelled a live-data acceptance.

Examples use the pinned official Rust MCP SDK. Set private client variables
through a secret store, keep stdout/stderr free of tokens, and inspect both
MCP transport status and tool-result semantics.

## r63 release acceptance
Use [RELEASE_TESTING.md](RELEASE_TESTING.md) as the current release procedure.
The portable tests/pages.cjs and tests/live-investigation.cjs accept BASE_URL,
TEST_OUTPUT and operator-supplied live case references; no private QA paths or
provider credentials are bundled. Existing older visual harnesses retain their
historical assumptions and are not the r63 multipage acceptance gate.
