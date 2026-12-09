mod pages;
use crate::replay::HOUR;
use axum::response::Html;
use chrono::Utc;
use maud::{DOCTYPE, Markup, html};
pub(crate) use pages::{compare_start, docs_page, history_page, home, investigate_start};
fn utc(at: i64, format: &str) -> String {
    chrono::DateTime::from_timestamp(at, 0)
        .map(|t| t.format(format).to_string())
        .unwrap_or_default()
}

use crate::{
    history::TradeCoverage,
    server::{StoryQuery, StoryResponse},
    token_story::{Fact, Story},
};

const CASES: [(&str, &str, &str); 3] = [
    (
        "SATINU",
        "wjtfbqJa2fGybxjmL7gqft2fW8S7mBRnx6aXDNTpump",
        "EqPDoXhYAgtupSPYUXnGxWyiGNKH1ZiFCVqCDJvQjH9k",
    ),
    (
        "CLAUDIA",
        "2j5SaS7xy776qCBpyPQbZjyQSAtKiFgrwjfErthnW2ZM",
        "Fe7bpDYCs74GqiCUF14HwgUMToPKV1d9mDYVX5BTohFr",
    ),
    (
        "SPCX",
        "SPCXxcqXj6e5dJDVNovHN8744zkbhM2bYudU45BimGb",
        "FjuBy7jjf9DXj9d3R7cHpvcnoFW2iQxf7F7P3vqx4Jza",
    ),
];
fn hour_choices(_selected: Option<u8>) -> Vec<u8> {
    (1..=24).collect()
}
fn query_path(story: &Story) -> String {
    let mut url =
        reqwest::Url::parse("https://example.invalid/stories").expect("fixed relative path");
    url.query_pairs_mut()
        .append_pair("mint", &story.mint)
        .append_pair("pool", &story.pool)
        .append_pair("endUtc", &utc(story.ends_at, "%Y-%m-%dT%H:%M"))
        .append_pair(
            "hours",
            &((story.ends_at - story.starts_at) / HOUR).to_string(),
        )
        .append_pair("network", "solana");
    format!("/stories?{}", url.query().unwrap_or_default())
}
fn derived_export(story: &Story) -> String {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut value = serde_json::json!({
        "schemaVersion":"memetrail-derived/1","network":"solana","mode":story.mode,
        "mint":story.mint,"pool":story.pool,"startsAt":story.starts_at,"endsAt":story.ends_at,
        "collectedAt":story.collected_at,"source":story.source,"coverage":story.coverage,
        "price":story.price,"facts":story.facts,"sampleActivity":story.sample_activity,"reportHash":story.report_hash,
        "observationHash":story.observation_hash,
        "investigationSummary":crate::investigation::summarize(story),
        "limits":"One pool; reported swaps may be partial. No raw candle/trade dump, trader identity, safety rating, causal or price prediction claim."
    });
    let bytes = serde_json::to_vec(&value).expect("typed export");
    value["receiptHash"] = serde_json::json!(crate::domain::sha256(&bytes));
    format!(
        "data:application/json;base64,{}",
        STANDARD.encode(serde_json::to_vec_pretty(&value).expect("typed export"))
    )
}
fn money(v: &str) -> String {
    let Ok(n) = v.parse::<f64>() else {
        return "Unavailable".into();
    };
    if !n.is_finite() {
        return "Unavailable".into();
    }
    if n >= 1_000_000.0 {
        format!("USD {:.2}M", n / 1_000_000.0)
    } else if n >= 1000.0 {
        format!("USD {:.2}K", n / 1000.0)
    } else if n > 0.0 && n < 0.01 {
        format!("USD {n:.3e}")
    } else if n < 1.0 {
        format!("USD {n:.4}")
    } else {
        format!("USD {n:.2}")
    }
}
fn compact_percent(value: &str) -> String {
    let Ok(n) = value.parse::<f64>() else {
        return "Unavailable".into();
    };
    if !n.is_finite() {
        return "Unavailable".into();
    }
    if n.abs() >= 1_000_000.0 {
        format!("{:.2}M", n / 1_000_000.0)
    } else if n.abs() >= 10_000.0 {
        format!("{:.2}K", n / 1_000.0)
    } else {
        format!("{n:.2}")
    }
}
fn time(at: i64) -> String {
    utc(at, "%d %b · %H:%M UTC")
}
fn title(f: &Fact) -> &'static str {
    match f {
        Fact::PriceMove { .. } => "Price moved within a closed hour",
        Fact::VolumeSpike { .. } => "Trading volume accelerated",
        Fact::LargeObservedTrade { .. } => "A large swap was reported",
    }
}
fn fact(f: &Fact, index: usize, story: &Story) -> Markup {
    html! {
        li.story-event id=(format!("event-{}",f.event_id(&story.mint,&story.pool))) data-story-fact data-at=(f.at()) data-kind=(f.kind()) data-event-id=(f.event_id(&story.mint,&story.pool)) {
            div.story-event-time { span { (time(f.at())) } }
            article {
                div.story-event-heading { span.story-event-number { (format!("{:02}",index+1)) } h3 { (title(f)) } }
                @match f {
                    Fact::PriceMove{bucket_start,open_usd,close_usd,change_percent,..}=>{
                        p { strong { (change_percent) "%" } " open-to-close in one observed hour." }
                        details { summary { "Inspect the price calculation" }
                            dl.story-definitions {
                                dt { "Hour starts" } dd { (time(*bucket_start)) }
                                dt { "Observed open" } dd { (open_usd) " USD" }
                                dt { "Observed close" } dd { (close_usd) " USD" }
                                dt { "Rule" } dd { "(close − open) / open × 100; absolute change ≥10%." }
                            }
                            p.soft { "Exact-decimal calculation checked. Provider prices are not independently verified on-chain." }
                        }
                    },
                    Fact::VolumeSpike{bucket_start,volume_usd,prior_median_usd,ratio,baseline_start,..}=>{
                        p { strong { (ratio.trim_end_matches('0').trim_end_matches('.')) "×" } " the median hourly volume of the preceding 12 consecutive hours." }
                        details { summary { "How this was calculated" }
                            dl.story-definitions {
                                dt { "Observed hour" } dd { (time(*bucket_start)) " → " (utc(f.at(),"%H:%M UTC")) }
                                dt { "Reported volume" } dd { (volume_usd) " USD" }
                                dt { "12-hour median" } dd { (prior_median_usd) " USD" }
                                dt { "Baseline starts" } dd { (time(*baseline_start)) }
                            }
                            p.soft { "Exact-decimal calculation checked; provider observations remain source-only." }
                            div.story-values { table { thead { tr { th scope="col" { "Baseline hour · UTC" } th scope="col" { "Volume · USD" } } } tbody {
                                @for c in story.baseline_candles.iter().chain(story.candles.iter()).filter(|c|c.at>=*baseline_start && c.at<*bucket_start) {
                                    tr { td { (time(c.at)) } td { (&c.volume) } }
                                }
                            } } }
                            p.soft { "This describes activity in this pool. It does not explain why the price moved." }
                        }
                    },
                    Fact::LargeObservedTrade{volume_usd,signature,direction,..}=>{
                        p { strong { (money(volume_usd)) } " · " (direction) " reported by CoinGecko." }
                        p.soft { "One qualifying swap in the returned sample, which may cover only part of this window. No trader identity is inferred." }
                        details { summary { "Inspect the reported transaction" }
                            p { "Reported value: " (volume_usd) " USD. This valuation has not been independently verified on-chain." }
                            @if let Some(signature)=signature {
                                a.source-link href=(format!("https://solscan.io/tx/{signature}")) target="_blank" rel="noopener noreferrer" { "Open transaction on Solscan ↗" }
                            } @else { p.soft { "No transaction signature was supplied." } }
                        }
                    }
                }
                div.event-verification {
                    button.button type="button" data-verify-event=(f.event_id(&story.mint,&story.pool)) hidden {
                        @if matches!(f,Fact::LargeObservedTrade{..}) { "Check on-chain context" } @else { "Check this calculation" }
                    }
                    div data-event-verification hidden aria-live="polite" {}
                }
                button.story-jump type="button" data-story-seek=(f.at()) { "Show on chart" }
            }
        }
    }
}
fn plot(story: &Story) -> Markup {
    let cs = &story.candles;
    let prices: Vec<f64> = cs.iter().filter_map(|c| c.close.parse().ok()).collect();
    let low = prices.iter().copied().reduce(f64::min).unwrap_or(0.0);
    let high = prices.iter().copied().reduce(f64::max).unwrap_or(0.0);
    let maxvol = cs
        .iter()
        .filter_map(|c| c.volume.parse::<f64>().ok())
        .reduce(f64::max)
        .unwrap_or(0.0);
    let x = |t: i64| {
        64.0 + 700.0 * (t - story.starts_at) as f64 / (story.ends_at - story.starts_at) as f64
    };
    let y = |p: f64| {
        if high > low {
            164.0 - 120.0 * (p - low) / (high - low)
        } else {
            100.0
        }
    };
    html! {
        div.story-chart-heading { div { p.story-eyebrow { "THE OBSERVED WINDOW" } h2 { "Price and activity" } } span.soft { "Hourly · USD" } }
        p.soft { "Closing price above; volume below. Missing hours stay disconnected. Axes show the full selected window." }
        svg.story-chart viewBox="0 0 820 300" role="img" aria-label="Hourly closing price and trading volume in USD, with gaps left unconnected" {
            @for v in if high>low {vec![low,(low+high)/2.0,high]}else{vec![low]} {
                line.story-grid x1="64" x2="764" y1=(y(v)) y2=(y(v)) {}
                text x="58" y=(y(v)+4.0) text-anchor="end" { (money(&v.to_string()).trim_start_matches("USD ")) }
            }
            text x="64" y="22" { "CLOSE · USD" }
            text x="64" y="205" { "VOLUME · USD" }
            text x="764" y="205" text-anchor="end" { (money(&maxvol.to_string())) }
            @for (i,c) in cs.iter().enumerate() {
                @let price=c.close.parse::<f64>().unwrap_or(0.0);
                @let v=c.volume.parse::<f64>().unwrap_or(0.0);
                @let h=if maxvol>0.0 {46.0*v/maxvol}else{0.0};
                g data-story-candle data-at=(c.at+HOUR) {
                    @if i>0 && c.at-cs[i-1].at==HOUR {
                        line.story-price x1=(x(cs[i-1].at+HOUR/2)) x2=(x(c.at+HOUR/2)) y1=(y(prices[i-1])) y2=(y(price)) {}
                    }
                    circle.story-price-dot cx=(x(c.at+HOUR/2)) cy=(y(price)) r="3" {
                        title { (time(c.at)) " · close " (c.close) " USD" }
                    }
                    rect.story-volume x=(x(c.at+HOUR/2)-6.0) y=(258.0-h) width="12" height=(h) {
                        title { (c.volume) " USD · " (time(c.at)) }
                    }
                }
            }
            @for t in [story.starts_at,(story.starts_at+story.ends_at)/2,story.ends_at] {
                text x=(x(t)) y="284" text-anchor=(if t==story.starts_at {"start"}else if t==story.ends_at {"end"}else{"middle"}) { (utc(t,"%H:%M")) }
            }
        }
        div.story-scrub data-story-controls hidden {
            button.button type="button" data-story-play aria-pressed="false" { "Play window" }
            label for="story-cursor" { "Review through" }
            input id="story-cursor" type="range" min=(story.starts_at) max=(story.ends_at) value=(story.ends_at) step="3600" aria-label="Review observations through this UTC hour";
            output for="story-cursor" data-story-time { (time(story.ends_at)) }
        }
    }
}
fn lookup(query: &StoryQuery, end: &str) -> Markup {
    html! {
                    form.story-search method="get" action="/stories" data-original-mint=(query.mint.as_deref().unwrap_or("")) {
                        input type="hidden" name="network" value="solana";
                        label for="story-mint" { "Solana token mint" }
                        div.story-search-row {
                            input id="story-mint" name="mint" value=(query.mint.as_deref().unwrap_or("")) placeholder="Paste the token’s mint address" required maxlength="44" spellcheck="false" autocomplete="off" aria-describedby="story-search-hint";
                            button.button.primary type="submit" { "Read the story →" }
                        }
                        div.story-window-inputs {
                            label for="story-end" { "Window ends · UTC" }
                            input id="story-end" type="datetime-local" name="endUtc" value=(end) step="3600" required;
                            label for="story-hours" { "Look back" }
                            select id="story-hours" name="hours" {
                                @for h in hour_choices(query.hours) { option value=(h) selected[query.hours.unwrap_or(24)==h] { (h) " hours" } }
                            }
                        }
                        @if let Some(pool)=&query.pool {
                            label for="story-selected-pool" { "Pool selection" }
                            select id="story-selected-pool" name="pool" data-story-selected-pool {
                                option value="" { "Automatic pool selection" }
                                option value=(pool) selected { (pool) }
                            }
                        }
                        p.soft id="story-search-hint" { "Paste a Solana mint. We look up its pools on CoinGecko, then read one historical window. No account or wallet needed." }

                        p.story-loading role="status" aria-live="polite" data-story-loading {}
                    }
                    section.story-history data-story-history hidden {
                        div.story-section-title { div { p.story-eyebrow { "ON THIS DEVICE" } h2 { "Recently explored" } } button.story-jump type="button" data-story-history-clear { "Clear history" } }
                        p.soft { "Only lookup parameters are kept in this browser. No account, cross-device sync or raw market-data archive." }
                        ul data-story-history-list {}
                        p.soft data-story-history-status role="status" aria-live="polite" {}
                    }

    }
}
fn fallback_stories(
    query: &StoryQuery,
    report: Option<&StoryResponse>,
    error: Option<&str>,
) -> Html<String> {
    let landing = report.is_none() && error.is_none() && query.mint.is_none();
    let end = query.end_utc.clone().unwrap_or_else(|| {
        let at = Utc::now().timestamp() / HOUR * HOUR;
        utc(at, "%Y-%m-%dT%H:%M")
    });
    Html(html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8"; meta name="viewport" content="width=device-width,initial-scale=1";
                meta name="theme-color" content="#0F1112";
                title { @if let Some(report)=report { (report.symbol.as_deref().unwrap_or("Token")) " · MemeTrail investigation" } @else { "MemeTrail · Follow the evidence" } }
                link rel="icon" href="/assets/memetrail-mark.svg";
                link rel="stylesheet" href="/assets/base.css";
                link rel="stylesheet" href="/assets/stories.css";
                link rel="stylesheet" href="/assets/lab.css";
                script type="module" src="/assets/lab.js" {}
                script type="module" src="/assets/stories.js" {}
                script type="module" src="/assets/investigation.js" {}
            }
            body class=(if landing {"story-screen lab-home"} else {"story-screen"}) {
                a.skip href="#main" { "Skip to story" }
                header.story-header {
                    a.story-brand href="/" { strong { "MemeTrail" } span { "Solana Mainnet · Read-only" } }
                    nav aria-label="Main navigation" { a href="#story-methodology" { "How it works" } }
                }
                main.story-page id="main" {
                    @if landing {
                        (maud::PreEscaped(include_str!("assets/fallback-hero.html")))
                        div.lab-lookup-heading id="lookup" {
                            p.story-eyebrow { "YOUR RESEARCH STARTS HERE" }
                            h2 { "Follow a token’s trail." }
                            p { "Paste a Solana mint. Choose a closed historical window. Read what the data supports." }
                        }
                    } @else if report.is_none() {
                        section.story-intro {
                            p.story-eyebrow { span.story-network-dot aria-hidden="true" {} "SOLANA MAINNET / OBSERVED HISTORY" }
                            h1 { "Every memecoin has a trail." br; em { "Follow the evidence." } }
                            p { "See when trading activity changed, inspect notable swaps, and trace every finding to its source." }
                        }
                    }
                    @if report.is_some() {
                        details.story-lookup-options { summary { "Change token or time window" } (lookup(query,&end)) }
                    } @else { (lookup(query,&end)) }
                    @if let Some(error)=error { aside.story-error role="alert" { h2 { "The story could not be loaded" } p { (error) } p.soft { "Your inputs are preserved. Check the mint and a closed UTC hour, then try again." } } }
                    @if let Some(report)=report {
                        @let story=&report.story;
                        section.story-result aria-label="Observed token story" data-story-result
                            data-story-path=(query_path(story)) data-story-mint=(&story.mint)
                            data-story-pool=(&story.pool) data-story-symbol=(report.symbol.as_deref().unwrap_or("Token"))
                            data-story-end=(story.ends_at) data-story-hours=((story.ends_at-story.starts_at)/HOUR)
                            data-story-hash=(&story.report_hash) {
                            aside.story-change data-story-changed hidden role="status" {
                                h2 { "The returned observations have changed" }
                                p { "This link identifies a lookup, not a frozen snapshot. The report below uses the source data returned now and differs from the report originally shared." }
                            }
                            header.story-result-title {
                                div { p.story-eyebrow { "OBSERVED MARKET HISTORY" } h1 { (report.symbol.as_deref().unwrap_or("Token")) " / " "USD" } p.soft { (time(story.starts_at)) " → " (time(story.ends_at)) } }
                                a.source-link href=(&story.source) target="_blank" rel="noopener noreferrer" { "View pool on GeckoTerminal ↗" }
                            }
                            p.story-mint { "Mint " code { (&story.mint) } }
                            div.story-share {
                                button.button type="button" data-story-share hidden { "Copy lookup link" }
                                a.button download="memetrail-report.json" href=(derived_export(story)) { "Download sourced report" }
                                p.soft data-story-share-status role="status" aria-live="polite" {}
                                label.story-share-fallback hidden { "Copy this lookup link" input data-story-share-link type="text" readonly aria-label="Shareable lookup link"; }
                            }

                            div.story-summary {
                                article { p { "Observed price change" } strong {
                                    @if let Some(value)=story.price.as_ref().and_then(|p|p.change_percent.as_ref()) { span.story-percent title=(format!("Exact calculated change: {value}%")) { (compact_percent(value)) "%" } } @else { "Unavailable" }
                                } p.soft { @if let Some(price)=&story.price { (time(price.first_hour)) " → " (time(price.last_closed_at)) } @else { "No closed candles returned" } } }
                                article { p { "Closed hourly candles" } strong { (story.coverage.observed_hours) span { " / " (story.coverage.expected_hours) } } p.soft { (story.coverage.missing_hours.len()) " missing · never filled in" } }
                                article { p { "Notable observations" } strong { (story.facts.len()) } p.soft { "Hourly price ≥10% · volume ≥3× · swaps ≥USD10K" } }
                                article { p { "Trades returned" } strong { (story.coverage.returned_trades) } p.soft {
                                    @match story.coverage.trade_coverage { TradeCoverage::Complete=>"Complete relative to source",TradeCoverage::Partial=>"Partial window coverage",TradeCoverage::Unavailable=>"Unavailable" }
                                } }
                            }
                            (summary_fallback(&report.summary))
                            div.story-reading-layout {
                                section.story-plot aria-label="Historical price chart" { (plot(story)) }
                                aside.story-reading-note id="story-methodology" { span.story-note-index { "01 / UNDERSTAND THE LIMITS" } h2 { "Observations, with context." }
                                    p { "A volume spike means more trading in this pool. It does not tell us why it happened." }
                                    p { "Reported swaps may cover only part of the window. These findings are neither a safety rating nor a buy signal." }
                                    p.soft { "Liquidity events were not requested for this story." }
                                    p.soft { (story.coverage.volume_evaluated_hours) " hourly volume observations evaluated; " (story.coverage.baseline_unavailable_hours.len()) " lack a complete non-zero 12-hour baseline." }
                                }
                            }
                            @if report.markets.len()>1 {
                                details.story-sources.story-compare-picker id="compare-pools" {
                                    summary { "Compare this token across pools" }
                                    p.soft { "Compare two or three discovered pools in the same UTC window. Each pool keeps its own coverage and source evidence." }
                                    form.story-compare-form method="get" action="/compare" {
                                        input type="hidden" name="mint" value=(&story.mint);
                                        input type="hidden" name="endUtc" value=(utc(story.ends_at,"%Y-%m-%dT%H:%M"));
                                        input type="hidden" name="hours" value=((story.ends_at-story.starts_at)/HOUR);
                                        input type="hidden" name="network" value="solana";
                                        @for (i,name) in ["poolA","poolB","poolC"].iter().enumerate().take(report.markets.len().min(3)) {
                                            label { (if i==0 {"First pool"}else if i==1{"Second pool"}else{"Optional third pool"})
                                                select name=(*name) {
                                                    @if i==2 { option value="" { "No third pool" } }
                                                    @for (j,m) in report.markets.iter().enumerate() {
                                                        option value=(&m.address) selected[j==i] { (m.venue.as_deref().unwrap_or("Pool")) " · " (&m.address[..6]) "…" (&m.address[m.address.len()-4..]) }
                                                    }
                                                }
                                            }
                                        }
                                        button.button type="submit" { "Compare pools →" }
                                    }
                                }
                            }
                            details.story-sources.story-flow-sample {
                                summary { "Reported flow sample · " (story.coverage.returned_trades) " trades" }
                                p.soft { "These are totals of the returned, non-anomalous trades only. Partial coverage is not full-market buy/sell pressure; absent hours are unknown." }
                                div.story-values tabindex="0" role="region" aria-label="Reported hourly trade sample" { table {
                                    thead { tr { th scope="col" { "Hour · UTC" } th scope="col" { "Buys / sells" } th scope="col" { "Buy USD" } th scope="col" { "Sell USD" } th scope="col" { "Net buy USD" } } }
                                    tbody { @for row in &story.sample_activity { tr { th scope="row" { (time(row.at)) } td { (row.buy_count) " / " (row.sell_count) } td { (&row.buy_volume_usd) } td { (&row.sell_volume_usd) } td { (&row.net_buy_volume_usd) } } } }
                                } }
                            }
                            section.story-timeline aria-label="Chronological findings" {
                                div.story-section-title { div { p.story-eyebrow { "WHAT STOOD OUT" } h2 { "Follow the evidence" } } p.soft { "UTC · observations in time order" } }
                                div.story-timeline-tools data-story-controls-extra hidden {
                                    label for="story-event-filter" { "Focus on" }
                                    select id="story-event-filter" data-story-filter {
                                        option value="all" { "All observations" }
                                        option value="price_move" { "Price moves" }
                                        option value="volume_spike" { "Volume spikes" }
                                        option value="large_observed_trade" { "Large reported swaps" }
                                    }
                                }
                                p.soft { (story.coverage.volume_evaluated_hours) " of " (story.coverage.observed_hours) " observed hours have a complete non-zero volume baseline. No baseline means unevaluated, not no activity." }
                                ol { @for (i,f) in story.facts.iter().enumerate() { (fact(f,i,story)) } }
                                p.story-no-facts data-story-empty hidden[!story.facts.is_empty()] { "No qualifying observations at this point. This does not establish that the token is safe or inactive." }
                            }
                            details.story-sources data-story-source-details {
                                summary { "Sources, exact values & coverage" }
                                p { "Pool " code { (&story.pool) } }
                                p.soft { (report.selection) }
                                form method="get" action="/stories" {
                                    input type="hidden" name="mint" value=(&story.mint);
                                    input type="hidden" name="endUtc" value=(query.end_utc.as_deref().unwrap_or(&end));
                                    input type="hidden" name="hours" value=(query.hours.unwrap_or(24));
                                    input type="hidden" name="network" value="solana";
                                    label { "Use a different discovered pool" select name="pool" { @for m in &report.markets {
                                        option value=(m.address) selected[m.address==story.pool] { (m.venue.as_deref().unwrap_or("DEX")) " · " (m.address) }
                                    } } }
                                    button.button type="submit" { "Read this pool" }
                                }
                                dl.story-definitions { dt { "Observation hash" } dd { code { (story.observation_hash) } } dt { "Derived report hash" } dd { code { (story.report_hash) } } dt { "Collected" } dd { (time(story.collected_at)) }
                                    dt { "Missing hourly starts" } dd { @if story.coverage.missing_hours.is_empty() { "None in this source window" } @else { @for at in &story.coverage.missing_hours { span { (time(*at)) "; " } } } }
                                }
                                p.soft { "Volume baseline: median of the 12 preceding consecutive closed hourly candles, including pre-window history, above zero. Threshold: at least 3×. Hours without a complete baseline are explicitly unevaluated. Percent change uses the first and last observed candle, not missing hours." }
                                div.story-values tabindex="0" role="region" aria-label="Exact recorded hourly values" { table { thead { tr { th scope="col" { "Hour start · UTC" } th scope="col" { "Close · USD" } th scope="col" { "Volume · USD" } } } tbody { @for c in &story.candles { tr data-story-row data-at=(c.at+HOUR) { th scope="row" { (time(c.at)) } td { (c.close) } td { (c.volume) } } } } } }
                            }
                        }
                    } @else {
                        section.story-examples id="story-examples" aria-label="Real historical examples" {
                            p.soft { "MemeTrail follows observed price, volume and reported swaps in one pool. It does not predict price or rate token safety. Missing observations remain visible as gaps." }
                            div.story-section-title { div { p.story-eyebrow { "START WITH A REAL CASE" } h2 { "Three windows worth exploring" } } }
                            p.soft { "Historical examples · 7–8 December 2026 · fetched from the source when opened. Results may vary with the returned coverage." }
                            div.story-case-grid { @for (i,(symbol,mint,pool)) in CASES.iter().enumerate() {
                                a.story-case href=(format!("/stories?mint={mint}&pool={pool}&endUtc=2026-12-08T01%3A00&hours=24&network=solana")) {
                                    span.story-case-index { (format!("0{}",i+1)) " / HISTORICAL" } h3 { (symbol) }
                                    p { @match i {0=>"Activity picked up after a short observed history.",1=>"Several hours crossed the volume threshold.",_=>"A volume spike and a large reported swap."} }
                                    span.story-case-action { "Read the evidence →" }
                                }
                            } }
                        }
                    }
                    footer.story-footer { span { "MemeTrail · Read-only Solana market history" } a href="https://www.coingecko.com/" target="_blank" rel="noopener noreferrer" { "Data provided by CoinGecko" } }
                }
            }
        }
    }.into_string())
}

fn comparison_chart(report: &crate::server::ComparisonReport) -> Markup {
    let rows: Vec<_> = report
        .rows
        .iter()
        .enumerate()
        .filter_map(|(i, r)| r.story.as_ref().map(|s| (i, s)))
        .collect();
    let indexed = |s: &Story, c: &crate::replay::Candle| -> f64 {
        let a = s
            .price
            .as_ref()
            .and_then(|p| p.open_usd.parse::<f64>().ok())
            .unwrap_or(0.0);
        let b = c.close.parse::<f64>().unwrap_or(0.0);
        if a > 0.0 { 100.0 * b / a } else { 100.0 }
    };
    let values: Vec<_> = rows
        .iter()
        .flat_map(|(_, s)| s.candles.iter().map(|c| indexed(s, c)))
        .filter(|x| x.is_finite())
        .collect();
    let low = values.iter().copied().reduce(f64::min).unwrap_or(0.0);
    let high = values.iter().copied().reduce(f64::max).unwrap_or(100.0);
    let x = |t: i64| {
        64.0 + 700.0 * (t - report.starts_at) as f64 / (report.ends_at - report.starts_at) as f64
    };
    let y = |n: f64| {
        if high > low {
            220.0 - 170.0 * (n - low) / (high - low)
        } else {
            130.0
        }
    };
    html! {
     section.story-plot.comparison-plot {
      h2 { "One window. Different markets." }
      p.soft { "Indexed closing price: each pool’s first observed open = 100. This is a comparison of changes, not equal prices. Gaps stay disconnected." }
      svg.story-chart viewBox="0 0 820 280" role="img" aria-label="Indexed historical closing prices of selected pools; missing hours remain disconnected" {
       @for value in [low,(low+high)/2.0,high] {
        line.story-grid x1="64" x2="764" y1=(y(value)) y2=(y(value)) {}
        text x="58" y=(y(value)+4.0) text-anchor="end" { (format!("{value:.1}")) }
       }
       @for (i,s) in &rows {
        @for pair in s.candles.windows(2).filter(|p|p[1].at-p[0].at==HOUR) {
         line class=(format!("comparison-line comparison-line-{i}")) x1=(x(pair[0].at+HOUR/2)) x2=(x(pair[1].at+HOUR/2)) y1=(y(indexed(s,&pair[0]))) y2=(y(indexed(s,&pair[1]))) {}
        }
        @for c in &s.candles {circle class=(format!("comparison-dot comparison-dot-{i}")) cx=(x(c.at+HOUR/2)) cy=(y(indexed(s,c))) r="2" {title{(&s.pool) " · " (time(c.at))}}}
       }
       @for t in [report.starts_at,(report.starts_at+report.ends_at)/2,report.ends_at] {
        text x=(x(t)) y="258" text-anchor=(if t==report.starts_at {"start"}else if t==report.ends_at {"end"}else{"middle"}) { (utc(t,"%H:%M")) }
       }
      }
     }
    }
}
fn fallback_comparison(
    query: &crate::history::compare::CompareQuery,
    report: Option<&crate::server::ComparisonReport>,
    error: Option<&str>,
) -> Html<String> {
    Html(html!{
  (DOCTYPE) html lang="en" {
   head {meta charset="utf-8";meta name="viewport" content="width=device-width,initial-scale=1";title{"MemeTrail · Compare markets"}
    link rel="stylesheet" href="/assets/base.css";link rel="stylesheet" href="/assets/stories.css";link rel="stylesheet" href="/assets/lab.css";
   }
   body.story-screen {
    a.skip href="#main" {"Skip to comparison"}
    header.story-header {a.story-brand href="/" {strong{"MemeTrail"}span{"Market investigation"}}nav aria-label="Main navigation" {a href="/stories" {"Explore a token"}}}
    main.story-page id="main" {
     section.story-intro {p.story-eyebrow{"SAME TOKEN / SAME UTC WINDOW"}h1{"Compare the markets."}p{"Read each pool’s price, activity and coverage side by side."}}
     @if let Some(error)=error {aside.story-error role="alert" {h2{"Comparison unavailable"}p{(error)}}}
     @if let Some(report)=report {
      p.story-mint {"Mint " code{(&report.mint)}}
      p.soft{(time(report.starts_at)) " → " (time(report.ends_at))}
      p.soft{(report.source_scope)}
      p.soft{(report.rows.iter().filter(|r|r.story.is_some()).count()) " / " (report.rows.len()) " selected pools returned a report; "
       (report.rows.iter().filter(|r|r.story.as_ref().is_some_and(|s|!s.candles.is_empty())).count()) " have observed price candles."}
      (comparison_summary_fallback(report))
      (comparison_chart(report))
      div.story-values.comparison-table tabindex="0" role="region" aria-label="Selected pool comparison" {
       table {caption{"Changes use each pool’s actual observed endpoints. Incomplete spans are not directly equivalent."}
        thead{tr{th scope="col"{"Pool"}th scope="col"{"Observed change"}th scope="col"{"Hourly volume · USD"}th scope="col"{"Coverage"}th scope="col"{"Evidence"}}}
        tbody{@for (i,row) in report.rows.iter().enumerate(){tr data-compared-pool=(&row.pool){
         th scope="row"{span class=(format!("comparison-key comparison-key-{i}")){(format!("0{}",i+1))}" "(row.venue.as_deref().unwrap_or("Pool"))br;code{(&row.pool)}}
         @if let Some(story)=&row.story {
          td{(story.price.as_ref().and_then(|p|p.change_percent.as_deref()).unwrap_or("Unavailable")) @if story.price.as_ref().and_then(|p|p.change_percent.as_ref()).is_some(){"%"}}
          td{(row.observed_volume_usd.as_deref().unwrap_or("Unavailable"))}
          td{(story.coverage.observed_hours) "/" (story.coverage.expected_hours) " hours"br;(format!("{:?}",story.coverage.trade_coverage)) " trades"br;(story.coverage.volume_evaluated_hours) "/" (story.coverage.observed_hours) " hours evaluated against a 12-hour baseline"}
          td{a.button href=(format!("{}#report={}",query_path(story),story.report_hash)){"Investigate pool →"}p.soft{(story.facts.len()) " observations"}}
         } @else {td colspan="4" {p.story-error{(row.error.as_deref().unwrap_or("Unavailable"))}}}
        }}}
       }
      }
     }
     details.story-sources open[report.is_none()] {summary{"Edit selected pools"}
      form.story-compare-form method="get" action="/compare" {
       input type="hidden" name="network" value="solana";
       label{"Solana mint" input name="mint" required value=(query.mint.as_deref().unwrap_or(""));}
       @for (label,name,value) in [("First pool","poolA",query.pool_a.as_deref()),("Second pool","poolB",query.pool_b.as_deref()),("Optional third","poolC",query.pool_c.as_deref())] {
        label{(label)input name=(name) value=(value.unwrap_or("")) required[name!="poolC"];}
       }
       label{"Ends · UTC" input type="datetime-local" name="endUtc" step="3600" required value=(query.end_utc.as_deref().unwrap_or(""));}
       label{"Hours" select name="hours"{@for h in hour_choices(query.hours){option value=(h) selected[query.hours.unwrap_or(24)==h]{(h)}}}}
       button.button type="submit"{"Compare pools →"}
      }
     }
     footer.story-footer{span{"MemeTrail · Read-only Solana market investigation"}a href="https://www.coingecko.com/" rel="noopener noreferrer" target="_blank"{"Data provided by CoinGecko"}}
    }
   }
  }
 }.into_string())
}

fn stitch_shell(payload: serde_json::Value, fallback: Html<String>) -> Html<String> {
    let json = serde_json::to_string(&payload)
        .expect("typed workbench bootstrap")
        .replace('&', "\\u0026")
        .replace('<', "\\u003c")
        .replace('>', "\\u003e");
    let body = fallback
        .0
        .split_once("<body")
        .and_then(|(_, s)| s.split_once('>'))
        .and_then(|(_, s)| s.rsplit_once("</body>"))
        .map(|(s, _)| s)
        .unwrap_or("");
    Html(format!(
        r##"<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><meta name="theme-color" content="#0F1112"><title>MemeTrail · Market investigation</title><link rel="icon" href="/assets/memetrail-mark.svg"><link rel="stylesheet" href="/assets/workbench.css"><script type="module" src="/assets/workbench.js"></script><script type="module" src="/assets/discovery.js"></script><link rel="stylesheet" href="/assets/technical.css"><link rel="stylesheet" href="/assets/pages.css"></head><body>{}<script id="memetrail-bootstrap" type="application/json">{json}</script><noscript><p>Event-time markers require JavaScript. The server-rendered report and UTC controls remain usable below.</p><link rel="stylesheet" href="/assets/base.css"><link rel="stylesheet" href="/assets/stories.css"><link rel="stylesheet" href="/assets/technical.css">{body}</noscript></body></html>"##,
        include_str!("assets/workbench.html")
    ))
}
pub(crate) fn stories(
    query: &StoryQuery,
    report: Option<&StoryResponse>,
    error: Option<&str>,
) -> Html<String> {
    if report.is_none() {
        return pages::investigate_start(query, error);
    }
    stitch_shell(
        serde_json::json!({"view":"story","query":query,"report":report,"error":error,"export":report.map(|r|derived_export(&r.story))}),
        fallback_stories(query, report, error),
    )
}
pub(crate) fn comparison(
    query: &crate::history::compare::CompareQuery,
    report: Option<&crate::server::ComparisonReport>,
    error: Option<&str>,
) -> Html<String> {
    if report.is_none() {
        return pages::compare_start(query, None, error);
    }
    stitch_shell(
        serde_json::json!({"view":"compare","query":query,"report":report,"error":error}),
        fallback_comparison(query, report, error),
    )
}

pub(crate) fn discovery(
    q: &crate::history::discovery::DiscoveryQuery,
    data: Option<&crate::history::discovery::Discovery>,
    error: Option<&str>,
) -> Html<String> {
    let fallback=Html(html!{
 (DOCTYPE)
 html lang="en" {
  head { meta charset="utf-8"; title { "MemeTrail · Find a Solana token" } }
  body { main {
   h1 { "Find a token on Solana" }
   p { "Search provider-supplied names, symbols or addresses. Check the mint; these are not safety labels or a verified memecoin category." }
   form method="get" action="/discover" {
    input type="hidden" name="network" value="solana";
    label { "Name, symbol or mint"
     input name="query" value=(q.query.as_deref().unwrap_or("")) maxlength="64";
    }
    button type="submit" { "Search" }
    a href="/discover" { "Explore trending pools" }
   }
   @if let Some(error)=error { p role="alert" { (error) } }
   @if let Some(data)=data {
    p { (time(data.fetched_at)) " · " (data.pools_returned) " pools · " (data.scope) }
    ul {
     @for item in &data.items {
      li {
       h2 { (item.name.as_deref().unwrap_or("Token")) " · " (item.symbol.as_deref().unwrap_or("Unknown symbol")) }
       code { (&item.mint) }
       a href=(format!("/stories?mint={}&hours=24&endUtc={}&network=solana",item.mint,utc(Utc::now().timestamp()/HOUR*HOUR,"%Y-%m-%dT%H:%M"))) { "Investigate last 24 closed hours" }
       p { (item.pools.len()) " matching pools" }
      }
     }
    }
    @if data.items.is_empty() { p { "No tokens returned. Try another name or paste a full mint." } }
   }
   a href="/stories" { "Paste a mint / choose UTC window" }
  } }
 }
 }.into_string());
    stitch_shell(
        serde_json::json!({"view":"discovery","query":StoryQuery::default(),"discoveryQuery":q,"discovery":data,"error":error}),
        fallback,
    )
}

fn summary_fallback(summary: &crate::investigation::Summary) -> Markup {
    html! {details.story-sources{summary{"Investigation overview · "(&summary.headline)}
     @for finding in &summary.findings {
      article{h3{(&finding.heading)}p{(&finding.text)}
       @for reference in &finding.evidence{a href=(format!("#event-{}",reference.event_id)){"Inspect source event →"}}
      }
     }
     h3{"What remains uncertain"}ul{@for limitation in &summary.limitations{li{(limitation)}}}
    }}
}

fn comparison_summary_fallback(report: &crate::server::ComparisonReport) -> Markup {
    let summary = &report.summary;
    html! {details.story-sources{summary{"Comparison readout · "(&summary.headline)}
    @if let Some(d)=&summary.largest_hourly_difference {
     p{(time(d.at)) " · same closed hour difference "(&d.difference_percentage_points)" percentage points."}
     p{"Pool A: "(&d.pool_a)" · open "(&d.open_a)" / close "(&d.close_a)" USD · change "(&d.change_percent_a)"%."}
     p{"Pool B: "(&d.pool_b)" · open "(&d.open_b)" / close "(&d.close_b)" USD · change "(&d.change_percent_b)"%."}
    }
    ul{@for limit in &summary.limitations{li{(limit)}}}
    }}
}
