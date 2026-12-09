// Deterministic summaries of existing observations; never an inferred cause.
use crate::token_story::{Fact, Story};
use schemars::JsonSchema;
use serde::Serialize;
#[derive(Clone, Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EventRef {
    pub event_id: String,
    pub report_hash: String,
    pub pool: String,
    pub kind: String,
    pub at: i64,
}
#[derive(Clone, Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Finding {
    pub code: String,
    pub heading: String,
    pub text: String,
    pub evidence: Vec<EventRef>,
    pub candle_hours: Vec<i64>,
}
#[derive(Clone, Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Summary {
    pub schema_version: String,
    pub report_hash: String,
    pub headline: String,
    pub findings: Vec<Finding>,
    pub limitations: Vec<String>,
}

fn utc(at: i64) -> String {
    chrono::DateTime::from_timestamp(at, 0)
        .map(|t| t.format("%d %b %H:%M UTC").to_string())
        .unwrap_or_default()
}
fn abs_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let parts = |s: &str| {
        crate::decimal::decimal_parts(s.trim_start_matches('-')).expect("validated decimal")
    };
    let ((au, asc), (bu, bsc)) = (parts(a), parts(b));
    let scale = asc.max(bsc);
    (au * num_bigint::BigUint::from(10u32).pow(scale - asc))
        .cmp(&(bu * num_bigint::BigUint::from(10u32).pow(scale - bsc)))
}
fn reference(s: &Story, f: &Fact) -> EventRef {
    EventRef {
        event_id: f.event_id(&s.mint, &s.pool),
        report_hash: s.report_hash.clone(),
        pool: s.pool.clone(),
        kind: f.kind().into(),
        at: f.at(),
    }
}
fn measure<'a>(code: &str, f: &'a Fact) -> Option<&'a str> {
    match (code, f) {
        ("largest_hourly_move", Fact::PriceMove { change_percent, .. }) => {
            Some(change_percent.as_str())
        }
        ("largest_volume_spike", Fact::VolumeSpike { ratio, .. }) => Some(ratio.as_str()),
        ("largest_sample_swap", Fact::LargeObservedTrade { volume_usd, .. }) => {
            Some(volume_usd.as_str())
        }
        _ => None,
    }
}

fn display_money(value: &str) -> String {
    let Ok(n) = value.parse::<f64>() else {
        return "unavailable USD value".into();
    };
    if n >= 1_000_000.0 {
        format!("USD{:.2}M", n / 1_000_000.0)
    } else if n >= 1000.0 {
        format!("USD{:.2}K", n / 1000.0)
    } else if n >= 0.01 {
        format!("USD{n:.2}")
    } else {
        format!("USD{n:.3e}")
    }
}
pub(crate) fn summarize(s: &Story) -> Summary {
    let mut findings = Vec::new();
    if let Some(p) = &s.price {
        findings.push(Finding{code:"observed_span".into(),heading:"The actual observed price span".into(),
   text:format!("{} from the first observed open at {} to the last observed close at {}. This uses the actual endpoints, not a filled-in window.",p.change_percent.as_ref().map(|v|format!("{v}%")).unwrap_or_else(||"Unavailable".into()),utc(p.first_hour),utc(p.last_closed_at)),evidence:vec![],candle_hours:vec![p.first_hour,p.last_closed_at-3600]});
    }
    let groups = [
        ("largest_hourly_move", "Largest observed hourly move"),
        ("largest_volume_spike", "Strongest volume spike"),
        ("largest_sample_swap", "Largest sampled swap"),
    ];
    for (code, heading) in groups {
        if let Some(f) = s
            .facts
            .iter()
            .filter(|f| measure(code, f).is_some())
            .max_by(|a, b| {
                abs_cmp(measure(code, a).unwrap(), measure(code, b).unwrap())
                    .then_with(|| b.at().cmp(&a.at()))
            })
        {
            let (text, candle_hours) = match f {
                Fact::PriceMove {
                    bucket_start,
                    change_percent,
                    ..
                } => (
                    format!(
                        "{}% open-to-close in the closed hour {} → {}. It is an observation, not an explanation of the move.",
                        change_percent,
                        utc(*bucket_start),
                        utc(f.at())
                    ),
                    vec![*bucket_start],
                ),
                Fact::VolumeSpike {
                    bucket_start,
                    ratio,
                    volume_usd,
                    prior_median_usd,
                    ..
                } => (
                    format!(
                        "At {}, reported hourly volume of about {} was {}× the preceding 12-hour median of about {}. The complete non-zero baseline supports this calculation, not a causal claim.",
                        utc(*bucket_start),
                        display_money(volume_usd),
                        ratio,
                        display_money(prior_median_usd)
                    ),
                    vec![*bucket_start],
                ),
                Fact::LargeObservedTrade {
                    volume_usd,
                    direction,
                    ..
                } => (
                    format!(
                        "CoinGecko reported about {} in a {} swap at {}. This is the largest qualifying swap in {} returned trades, not the largest trade in the entire market. USD valuation is unverified.",
                        display_money(volume_usd),
                        direction,
                        utc(f.at()),
                        s.coverage.returned_trades
                    ),
                    vec![],
                ),
            };
            findings.push(Finding {
                code: code.into(),
                heading: heading.into(),
                text,
                evidence: vec![reference(s, f)],
                candle_hours,
            });
        }
    }
    let headline = if s.candles.is_empty() {
        "No closed candle observations; price movement is unavailable.".into()
    } else {
        format!(
            "{} threshold events · {}/{} closed hours observed",
            s.facts.len(),
            s.coverage.observed_hours,
            s.coverage.expected_hours
        )
    };
    let mut limitations=vec!["One selected pool only; observations do not establish cause, trader identity, token safety or a recommendation.".into(),"Source math is separate from on-chain context checks. USD valuation and program-specific swap/vault attribution remain unverified.".into()];
    if !s.coverage.missing_hours.is_empty() {
        limitations.push(format!(
            "{} missing closed hours stay gaps; missing volume is not zero.",
            s.coverage.missing_hours.len()
        ));
    }
    if s.coverage.trade_coverage != crate::history::TradeCoverage::Complete {
        limitations.push(format!("{:?} trade coverage: conclusions about swaps and buy/sell aggregates apply only to the returned sample.",s.coverage.trade_coverage));
    }
    if !s.coverage.baseline_unavailable_hours.is_empty() {
        limitations.push(format!("{} observed hours lack a complete non-zero 12-hour volume baseline and were not evaluated for a volume spike.",s.coverage.baseline_unavailable_hours.len()));
    }
    if s.facts.is_empty() {
        limitations.push("No threshold events were found in the returned observations; this is not proof of no activity.".into());
    }
    Summary {
        schema_version: "investigation-summary/1".into(),
        report_hash: s.report_hash.clone(),
        headline,
        findings,
        limitations,
    }
}
#[derive(Clone, Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HourDifference {
    pub at: i64,
    pub pool_a: String,
    pub pool_b: String,
    pub report_hash_a: String,
    pub report_hash_b: String,
    pub change_percent_a: String,
    pub change_percent_b: String,
    pub difference_percentage_points: String,
    pub open_a: String,
    pub close_a: String,
    pub open_b: String,
    pub close_b: String,
}
#[derive(Clone, Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ComparisonSummary {
    pub schema_version: String,
    pub selected_pools: usize,
    pub observed_pools: usize,
    pub common_hours: Vec<i64>,
    pub headline: String,
    pub largest_hourly_difference: Option<HourDifference>,
    pub limitations: Vec<String>,
}
fn units(value: &str) -> num_bigint::BigInt {
    let neg = value.starts_with('-');
    let (u, scale) =
        crate::decimal::decimal_parts(value.trim_start_matches('-')).expect("four-decimal change");
    let n = num_bigint::BigInt::from(u * num_bigint::BigUint::from(10u32).pow(4 - scale));
    if neg { -n } else { n }
}
fn difference_text(a: &str, b: &str) -> String {
    let n = units(a) - units(b);
    let n = if n < 0.into() { -n } else { n };
    let text = format!("{:0>5}", n.to_string());
    format!("{}.{}", &text[..text.len() - 4], &text[text.len() - 4..])
}
pub(crate) fn compare(rows: &[crate::server::ComparedPool]) -> ComparisonSummary {
    let stories: Vec<_> = rows
        .iter()
        .filter_map(|r| r.story.as_ref())
        .filter(|s| !s.candles.is_empty())
        .collect();
    let common_hours: Vec<_> = if stories.len() < 2 {
        vec![]
    } else {
        stories[0]
            .candles
            .iter()
            .filter(|c| {
                stories
                    .iter()
                    .all(|s| s.candles.iter().any(|other| other.at == c.at))
            })
            .map(|c| c.at)
            .collect()
    };
    let mut largest: Option<HourDifference> = None;
    for &at in &common_hours {
        for i in 0..stories.len() {
            for j in i + 1..stories.len() {
                let a = stories[i];
                let b = stories[j];
                let ca = a.candles.iter().find(|c| c.at == at).unwrap();
                let cb = b.candles.iter().find(|c| c.at == at).unwrap();
                if let (Some(pa), Some(pb)) = (
                    crate::token_story::candle_change(ca),
                    crate::token_story::candle_change(cb),
                ) {
                    let difference = difference_text(&pa, &pb);
                    if largest.as_ref().is_none_or(|current| {
                        abs_cmp(&difference, &current.difference_percentage_points).is_gt()
                    }) {
                        largest = Some(HourDifference {
                            at,
                            pool_a: a.pool.clone(),
                            pool_b: b.pool.clone(),
                            report_hash_a: a.report_hash.clone(),
                            report_hash_b: b.report_hash.clone(),
                            change_percent_a: pa,
                            change_percent_b: pb,
                            difference_percentage_points: difference,
                            open_a: ca.open.clone(),
                            close_a: ca.close.clone(),
                            open_b: cb.open.clone(),
                            close_b: cb.close.clone(),
                        });
                    }
                }
            }
        }
    }
    let headline = if common_hours.is_empty() {
        format!(
            "No directly comparable closed hours across {} of {} selected pools with observations.",
            stories.len(),
            rows.len()
        )
    } else {
        format!(
            "{} shared closed hours across {} of {} selected pools with observations.",
            common_hours.len(),
            stories.len(),
            rows.len()
        )
    };
    ComparisonSummary{schema_version:"pool-summary/1".into(),selected_pools:rows.len(),observed_pools:stories.len(),common_hours,headline,largest_hourly_difference:largest,limitations:vec![
 "Only pools with returned price candles participate; empty or failed pools remain unavailable. This is not token-wide coverage.".into(),
 "Hourly differences compare the same UTC hour using each pool's open-to-close return, truncated to four decimal places. This is not an executable spread or an arbitrage opportunity.".into(),
 "Sources were fetched independently, not as an atomic market snapshot. Different observed endpoint spans must not be ranked as equivalent whole-window returns.".into()]}
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        domain::{Mode, WSOL},
        history::TradeCoverage,
        replay::Candle,
        token_story::{Coverage, PriceSpan},
    };
    fn story() -> Story {
        Story {
            schema_version: "token-story/2".into(),
            report_hash: "a".repeat(64),
            observation_hash: "b".repeat(64),
            mode: Mode::Fixture,
            mint: WSOL.into(),
            pool: crate::replay::PROBE_POOL.into(),
            starts_at: 1800000000,
            ends_at: 1800007200,
            collected_at: 1800007200,
            source: "https://example.invalid/fixture".into(),
            coverage: Coverage {
                expected_hours: 2,
                observed_hours: 1,
                missing_hours: vec![1800003600],
                trade_coverage: TradeCoverage::Partial,
                returned_trades: 1,
                liquidity: "not_requested".into(),
                volume_evaluated_hours: 0,
                baseline_unavailable_hours: vec![1800000000],
            },
            price: Some(PriceSpan {
                first_hour: 1800000000,
                last_closed_at: 1800003600,
                open_usd: "100".into(),
                close_usd: "80".into(),
                change_percent: Some("-20.0000".into()),
            }),
            facts: vec![Fact::PriceMove {
                at: 1800003600,
                bucket_start: 1800000000,
                open_usd: "100".into(),
                close_usd: "80".into(),
                change_percent: "-20.0000".into(),
            }],
            candles: vec![Candle {
                at: 1800000000,
                open: "100".into(),
                high: "100".into(),
                low: "80".into(),
                close: "80".into(),
                volume: "1".into(),
            }],
            baseline_candles: vec![],
            sample_activity: vec![],
        }
    }
    #[test]
    fn overview_links_real_facts_and_keeps_missing_data_explicit() {
        let s = story();
        let before = serde_json::to_value(&s).unwrap();
        let summary = summarize(&s);
        assert_eq!(summary.report_hash, s.report_hash);
        assert!(
            summary
                .findings
                .iter()
                .any(|f| f.code == "observed_span" && f.text.contains("-20.0000% from"))
        );
        assert!(!summary.findings.iter().any(|f| f.text.contains("%%")));
        assert!(
            summary
                .findings
                .iter()
                .any(|f| f.code == "largest_hourly_move" && f.text.contains("-20.0000"))
        );
        let refs: Vec<_> = summary.findings.iter().flat_map(|f| &f.evidence).collect();
        assert!(!refs.is_empty());
        for r in refs {
            assert!(
                s.facts
                    .iter()
                    .any(|f| f.event_id(&s.mint, &s.pool) == r.event_id)
            );
            assert_eq!(r.report_hash, s.report_hash);
        }
        assert!(summary.limitations.iter().any(|s| s.contains("1 missing")));
        assert!(summary.limitations.iter().any(|s| s.contains("Partial")));
        assert_eq!(serde_json::to_value(&s).unwrap(), before);
    }
    #[test]
    fn overview_never_calls_empty_observations_zero_or_safe() {
        let mut s = story();
        s.candles.clear();
        s.facts.clear();
        s.price = None;
        s.coverage.observed_hours = 0;
        let summary = summarize(&s);
        assert!(summary.headline.contains("No closed"));
        assert!(summary.findings.is_empty());
    }
    fn row(s: Story) -> crate::server::ComparedPool {
        crate::server::ComparedPool {
            pool: s.pool.clone(),
            venue: Some("fixture".into()),
            observed_volume_usd: Some("1".into()),
            story: Some(s),
            error: None,
        }
    }
    #[test]
    fn comparison_uses_same_hours_and_counts_failed_or_empty_rows() {
        let a = story();
        let mut b = story();
        b.pool = crate::domain::USDC_MINT.into();
        b.report_hash = "c".repeat(64);
        b.candles[0].close = "120".into();
        let rows = vec![
            row(a),
            row(b.clone()),
            crate::server::ComparedPool {
                pool: crate::domain::WSOL.into(),
                venue: None,
                story: None,
                observed_volume_usd: None,
                error: Some("unavailable".into()),
            },
        ];
        let sum = compare(&rows);
        assert_eq!(sum.selected_pools, 3);
        assert_eq!(sum.observed_pools, 2);
        assert_eq!(sum.common_hours, vec![1800000000]);
        let d = sum.largest_hourly_difference.unwrap();
        assert_eq!(d.change_percent_a, "-20.0000");
        assert_eq!(d.change_percent_b, "20.0000");
        assert_eq!(d.difference_percentage_points, "40.0000");
        b.candles[0].at += 3600;
        let sum = compare(&[row(story()), row(b)]);
        assert!(sum.common_hours.is_empty());
        assert!(sum.largest_hourly_difference.is_none());
    }
    #[test]
    fn comparison_keeps_tiny_prices_exact_and_does_not_fill_gaps() {
        let mut a = story();
        let mut b = story();
        b.pool = crate::domain::USDC_MINT.into();
        a.candles[0].open = "0.000000000000000001".into();
        a.candles[0].close = "0.0000000000000000015".into();
        b.candles[0].open = "0.000000000000000001".into();
        b.candles[0].close = "0.0000000000000000005".into();
        let result = compare(&[row(a), row(b)])
            .largest_hourly_difference
            .unwrap();
        assert_eq!(result.difference_percentage_points, "100.0000");
    }
}
