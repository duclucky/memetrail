use super::*;
use crate::history::compare::CompareQuery;

pub(crate) fn navigation(active: &str) -> Markup {
    navigation_to(active, "#app-main")
}
pub(super) fn navigation_to(active: &str, target: &str) -> Markup {
    html! {
        a.skip href=(target) { "Skip to content" }
        header.site-header {
            a.site-brand href="/" aria-label="MemeTrail home" { "MEME " span { "//" } " TRAIL" }
            nav.site-navigation aria-label="Main navigation" {
                @for (key, href, label) in [("home","/","Home"),("discover","/discover","Discover"),("investigate","/stories","Investigate"),("compare","/compare","Compare"),("history","/history","History"),("docs","/docs","Docs")] {
                    a href=(href) data-nav=(key) aria-current=[(key==active).then_some("page")] { (label) }
                }
            }
            details.site-mobile-menu {
                summary { "Menu" }
                nav aria-label="Mobile navigation" {
                    @for (key, href, label) in [("home","/","Home"),("discover","/discover","Discover"),("investigate","/stories","Investigate"),("compare","/compare","Compare"),("history","/history","History"),("docs","/docs","Docs")] {
                        a href=(href) data-nav=(key) aria-current=[(key==active).then_some("page")] { (label) }
                    }
                }
            }
        }
    }
}
fn frame(
    title: &str,
    active: &str,
    content: Markup,
    hero: bool,
    interactive: bool,
) -> Html<String> {
    Html(html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8"; meta name="viewport" content="width=device-width,initial-scale=1";
                meta name="theme-color" content="#000000";
                title { (title) " · MemeTrail" }
                link rel="icon" href="/assets/memetrail-mark.svg";
                link rel="stylesheet" href="/assets/workbench.css";
                link rel="stylesheet" href="/assets/technical.css";
                link rel="stylesheet" href="/assets/pages.css";
                @if hero { script type="module" src="/assets/technical.js" {} }
                @if interactive { script type="module" src="/assets/pages.js" {} }
            }
            body class="feature-page" data-page=(active) data-view=(if hero {"landing"} else {active}) {
                (navigation(active))
                main id="app-main" class=(if hero {"home-content"} else {"page-content"}) { (content) }
                footer.site-footer {
                    span { "Solana Mainnet · Read-only · No account or wallet" }
                    a href="https://www.coingecko.com/en/api" target="_blank" rel="noopener noreferrer" { "Data provided by CoinGecko" }
                    a href="/docs/data-quality" { "Evidence and limits" }
                }
            }
        }
    }.into_string())
}
pub(crate) fn home() -> Html<String> {
    frame(
        "Trace the move",
        "home",
        html! {
            (maud::PreEscaped(include_str!("../assets/landing-hero.html")))
            section.home-paths aria-labelledby="choose-path" {
                div.page-heading { span.technical-label { "Start with a question" } h2 id="choose-path" { "One investigation. A clearer trail." } p { "Find the token, put the move in time, then inspect what the evidence supports." } }
                div.feature-links {
                    a href="/discover" { span.technical-label { "Discovery" } h3 { "Find a token." } p { "Search a name, symbol or exact Solana mint." } span { "Explore tokens ↗" } }
                    a href="/stories" { span.technical-label { "Investigation" } h3 { "Reconstruct the move." } p { "Read closed-hour events, gaps and source evidence." } span { "Open an investigation ↗" } }
                    a href="/compare" { span.technical-label { "Comparison" } h3 { "Follow the same moment." } p { "Compare selected pools without hiding missing observations." } span { "Compare pools ↗" } }
                }
            }
            section.home-docs { div { span.technical-label { "Understand the evidence" } h2 { "Know what the data can prove." } p { "Practical guides, event rules, data limits and agent integration — in one documentation hub." } } a.btn href="/docs" { "Read the documentation ↗" } }
        },
        true,
        false,
    )
}
fn window_fields(end: Option<&str>, hours: Option<u8>) -> Markup {
    let default_end = utc(Utc::now().timestamp() / HOUR * HOUR, "%Y-%m-%dT%H:%M");
    html! {
        div.form-grid {
            label { span { "Window ends · UTC" } input.input type="datetime-local" name="endUtc" step="3600" required value=(end.unwrap_or(&default_end)); small { "Use the start of a closed UTC hour." } }
            label { span { "Hours to investigate" } select.select name="hours" {
                @for h in 1..=24 { option value=(h) selected[hours.unwrap_or(24)==h] { (h) "h" } }
            } }
        }
        input type="hidden" name="network" value="solana";
    }
}
pub(crate) fn investigate_start(query: &StoryQuery, error: Option<&str>) -> Html<String> {
    frame(
        "Investigate a token",
        "investigate",
        html! {
            div.page-heading { span.technical-label { "Investigation" } h1 { "Investigate a token" } p { "Choose a Solana mint and a closed UTC window. Start with coverage, then follow the events." } }
            @if let Some(error)=error { aside.notice-banner role="alert" { (error) } }
            form.tool-form method="get" action="/stories" {
                label { span { "Solana token mint" } input.input name="mint" required minlength="32" maxlength="44" autocomplete="off" spellcheck="false" value=(query.mint.as_deref().unwrap_or("")) placeholder="Paste the full mint address"; }
                p.text-muted { "Looking for a name or symbol? " a href="/discover" { "Discover a token first." } }
                (window_fields(query.end_utc.as_deref(),query.hours))
                button.btn.btn-primary type="submit" { "Read this window →" }
            }
            div.help-links { a href="/docs/getting-started" { "Your first investigation ↗" } a href="/docs/data-quality" { "How to read coverage ↗" } }
        },
        false,
        false,
    )
}
pub(crate) fn compare_start(
    query: &CompareQuery,
    catalog: Option<&StoryResponse>,
    error: Option<&str>,
) -> Html<String> {
    if let Some(report) = catalog.filter(|r| r.markets.len() < 2) {
        return frame(
            "Compare pools",
            "compare",
            html! {
                div.page-heading { span.technical-label { "Pool comparison" } h1 { "Compare pools" } p { "A comparison needs at least two distinct source-returned pools." } }
                p.notice-banner role="status" { "Only one pool was returned for this mint. There is no second discovered pool to compare." }
                div.help-links {
                    a.btn.btn-primary data-keep-focus href=(query_path(&report.story)) { "Inspect the available pool →" }
                    a href="/compare" { "Choose another token" }
                }
                p.page-note { "This is the current bounded source catalog, not proof that no other pool exists." }
            },
            false,
            true,
        );
    }
    frame(
        "Compare pools",
        "compare",
        html! {
            div.page-heading { span.technical-label { "Pool comparison" } h1 { "Compare pools" } p { "One token, one UTC window, separate source coverage for each selected pool." } }
            @if let Some(error)=error { aside.notice-banner role="alert" { (error) } }
            @if let Some(report)=catalog {
                section.selection-context { h2 { "Choose from discovered pools" } p { "CoinGecko catalog · first page, up to 20 active pools. Pool ranking is not a safety rating." } }
                form.tool-form method="get" action="/compare" {
                    input type="hidden" name="mint" value=(report.story.mint);
                    (window_fields(query.end_utc.as_deref(),query.hours))
                    @for (index,(name,label)) in [("poolA","First pool"),("poolB","Second pool"),("poolC","Third pool · optional")].iter().enumerate() {
                        label { span { (label) } select.select name=(name) required[index<2] {
                            @if index==2 { option value="" selected { "Two pools only" } }
                            @for (i,market) in report.markets.iter().enumerate() {
                                option value=(&market.address) selected[index<2&&i==index] { (market.venue.as_deref().unwrap_or("Unknown venue")) " · " (&market.address) }
                            }
                        } }
                    }
                    button.btn.btn-primary type="submit" { "Compare selected pools →" }
                    a href="/compare" { "Choose a different token" }
                }
            } @else {
                form.tool-form method="get" action="/compare" {
                    label { span { "Solana token mint" } input.input name="mint" required minlength="32" maxlength="44" autocomplete="off" spellcheck="false" value=(query.mint.as_deref().unwrap_or("")) placeholder="Paste the full mint address"; }
                    (window_fields(query.end_utc.as_deref(),query.hours))
                    p.text-muted { "Load the source catalog, then choose two or three distinct pools." }
                    button.btn.btn-primary type="submit" { "Find pools →" }
                    a href="/discover" { "Find a token by name or symbol" }
                }
            }
            p.page-note { "Missing hours remain unknown. Observed differences are research leads, not executable spreads or price forecasts." }
        },
        false,
        true,
    )
}
pub(crate) fn history_page() -> Html<String> {
    frame(
        "Your investigations",
        "history",
        html! {
            div.page-heading { span.technical-label { "History · this device" } h1 { "Your investigations" } p { "Return to a lookup and continue where you left off. Reopening a reference refetches the source; it is not a frozen snapshot." } }
            div.history-toolbar { p id="history-page-status" role="status" { "Only lookup references are stored on this device. JavaScript displays them below." } button.btn id="clear-page-history" type="button" { "Clear history" } }
            div id="history-page-list" class="history-page-list" {}
            noscript { p.notice-banner { "History is stored only in this browser and needs JavaScript to read it. No history or account is stored on the server." } }
            p.page-note { "At most 20 lookup references. No account, synchronization or stored market-data archive." }
            a.btn.btn-primary href="/discover" { "Start another investigation ↗" }
        },
        false,
        true,
    )
}
pub(crate) fn docs_page(slug: &str) -> Option<Html<String>> {
    let (title, body) = match slug {
        "" => (
            "MemeTrail documentation",
            html! {
                p.lede { "A practical guide to investigating Solana market observations — and knowing where the evidence stops." }
                div.doc-grid {
                    @for (href,name,description) in [("getting-started","Your first investigation","From token search to a source-bound finding."),("methodology","How events are detected","Exact event rules, baselines and report identities."),("data-quality","Read the limits","Coverage, sampling, stale results and unverified checks."),("api","API and MCP","Read-only agent tools and safe private integration.")] {
                        a.doc-card href=(format!("/docs/{href}")) { h2 { (name) } p { (description) } span { "Read guide ↗" } }
                    }
                }
            },
        ),
        "getting-started" => (
            "Your first investigation",
            html! {
                h2 { "Find the right mint" } p { "Open Discover and search a token name, symbol or full Solana mint. Compare the full mint address before selecting: different tokens can share a name." }
                h2 { "Choose closed UTC hours" } p { "Investigations cover 1–24 hours within the preceding 180 days. The end must be at minute 00 of a closed UTC hour. UTC is not your local time." }
                h2 { "Read coverage before the chart" } p { "6/6 hours means six observed hourly candles in this pool. It does not mean every trade was returned. Missing candles remain gaps." }
                h2 { "Open an event" } p { "Select an event or chart marker to inspect source inputs, the event ID and report hash. Check the calculation or eligible finalized transaction context, then read each field's status." }
                h2 { "Keep the investigation time" } p { "Investigate around an event using a 3, 7 or 13-hour neighbourhood. Switch or compare pools while keeping the timestamp. Evidence remains specific to its source pool." }
                h2 { "Revisit and share" } p { "History stores at most 20 references on this device. Share links refetch observations; exports contain derived findings, coverage and references, not bulk raw candles or trades." }
                a.btn.btn-primary href="/discover" { "Find a token →" }
            },
        ),
        "methodology" => (
            "How events are detected",
            html! {
                h2 { "Price moves" } p { "An absolute hourly open-to-close change of at least 10%: (close − open) / open × 100. This is one observed closed hour, not a prediction or an explanation of cause." }
                h2 { "Volume spikes" } p { "Hourly volume at least 3× the median of 12 preceding consecutive closed hourly volumes with a usable non-zero baseline. Missing or unusable baselines remain unevaluated." }
                h2 { "Large reported swaps" } p { "Source-reported trades of at least USD 10,000 within at most two pages or 200 returned trades. This is a bounded sample, not a complete market flow." }
                h2 { "Exact inputs and identities" } p { "Canonical decimal inputs are retained independently from display rounding. Each finding has a deterministic event ID; a report hash binds observations and derived results." }
                h2 { "Source calculations and Mainnet checks" } p { "Source math checks validate calculations. Eligible transaction checks inspect finalized Solana Mainnet signature, status, time, mint/pool context and supported token amounts. They do not establish cause, trader identity or safety." }
            },
        ),
        "data-quality" => (
            "Read the limits",
            html! {
                h2 { "Observed, missing and sampled" } p { "Missing candles are unknown, not zero. Each pool retains its own coverage, collection time and errors. A comparison is not an atomic token-wide market snapshot." }
                h2 { "Current discovery, historical observations" } p { "Discovery examines the first page of up to 20 source-ranked active pools. Names, symbols and rankings are provider metadata, not verified memecoin classifications, historical ranks or safety labels." }
                h2 { "Fresh does not mean live price" } p { "Freshness describes when a historical lookup was collected. A fresh fetch is not a streaming price. Reopening a shared lookup may return changed observations." }
                h2 { "Verification states" } dl {
                    dt { "Calculation checked" } dd { "The source calculation was checked, not an on-chain cause." }
                    dt { "Transaction context checked" } dd { "The supported finalized transaction/context checks passed. Read each returned field." }
                    dt { "Unverified" } dd { "The claim was not established. USD valuation and swap-instruction attribution remain explicitly unverified." }
                    dt { "Unavailable or mismatch" } dd { "Evidence could not be checked or did not match. Do not turn it into a pass." }
                }
                h2 { "Recovery" } p { "409: reload the changed or expired report and select the event again. 429: wait for the stated retry/quota window. 503: source unavailable; keep the lookup inputs and try later. Live results never substitute fixtures." }
                h2 { "Read-only boundaries" } p { "No signing, broadcasting, custody, wallet connection, accounts, safety ratings, causal inference, trading advice or price forecasts." }
            },
        ),
        "api" => (
            "API and MCP",
            html! {
                p.lede { "The website and optional private agent gateway use the same read-only analysis and shared provider quota." }
                div.doc-table { table { thead { tr { th { "REST GET" } th { "MCP tool" } } } tbody {
                    @for (route,tool) in [("/v1/discovery","discover_token"),("/v1/stories/window","investigate_token"),("/v1/stories/compare","compare_pools"),("/v1/stories/verify","verify_event")] {
                        tr { td { code { (route) } } td { code { (tool) } } }
                    }
                } } }
                h2 { "Connection" } p { "An operator supplies the private gateway address and a separate integration Bearer token through your client secret store. Streamable HTTP MCP uses /mcp; REST schema uses /v1/openapi.json. Never use a CoinGecko key, RPC URL or database credential as an agent token." }
                h2 { "Parameters" } p { "Use network=solana, a full mint and source-returned pools. endUtc is YYYY-MM-DDTHH:00, UTC, without seconds/Z/offset; hours is an integer from 1 to 24. Keep the exact mint, pool, window, eventId and reportHash for verification." }
                h2 { "Read the result" } p { "HTTP 200 is not enough: inspect MCP isError, structuredContent, coverage and individual checks. The gateway is private Bearer access, not public OAuth. No public redistribution entitlement is implied." }
                h2 { "Shared limits" } p { "Each integration shares 6 data actions/minute, 60 HTTP requests/minute and 2 active data actions across REST/MCP. The source uses one durable budget: 8,000 attempts/day, 250/minute and a 10% monthly reserve; actual entitlement can tighten it." }
            },
        ),
        _ => return None,
    };
    Some(frame(
        title,
        "docs",
        html! {
            div.docs-layout {
                aside.docs-sidebar aria-label="Documentation sections" {
                    span.technical-label { "Documentation" }
                    @for (key,label) in [("","Overview"),("getting-started","Getting started"),("methodology","Methodology"),("data-quality","Data quality"),("api","API and MCP")] {
                        a href=(if key.is_empty(){"/docs".to_owned()}else{format!("/docs/{key}")}) aria-current=[(key==slug).then_some("page")] { (label) }
                    }
                }
                article.docs-article { span.technical-label { "MemeTrail / Docs" } h1 { (title) } (body) }
            }
        },
        false,
        false,
    ))
}
