use super::*;
use crate::{
    domain::USDC_MINT,
    domain::WSOL,
    history::TradeCoverage,
    replay::{Case, HOUR, Trade},
};

fn window() -> HistoricalWindow {
    let start = 500_000 * HOUR;
    let candles = (0..24)
        .map(|i| Candle {
            at: start + i * HOUR,
            open: "10".into(),
            high: "12".into(),
            low: "9".into(),
            close: "11".into(),
            volume: if i == 12 { "300".into() } else { "100".into() },
        })
        .collect();
    let mut w = HistoricalWindow {
        replay: Case {
            id: String::new(),
            mode: Mode::Live,
            title: "Synthetic unit case".into(),
            pool: crate::replay::PROBE_POOL.into(),
            starts_at: start,
            ends_at: start + 24 * HOUR,
            collected_at: start + 24 * HOUR,
            candles,
            events: vec![Trade {
                id: "unit".into(),
                at: start + 13 * HOUR,
                signature: None,
                kind: "sell".into(),
                from_mint: WSOL.into(),
                to_mint: USDC_MINT.into(),
                from_amount: "1".into(),
                to_amount: "10000".into(),
                volume: "10000".into(),
            }],

            expected_buckets: 24,
            trades_bounded: true,
            source: None,
        },
        price_mint: WSOL.into(),
        trade_coverage: TradeCoverage::Partial,
        observation_hash: String::new(),
    };
    w.seal();
    w
}
#[test]
fn detects_exact_thresholds_and_reports_source_limitations() {
    let r = analyze(&window(), WSOL).unwrap();
    assert_eq!(r.coverage.observed_hours, 24);
    assert_eq!(r.coverage.trade_coverage, TradeCoverage::Partial);
    assert_eq!(r.coverage.liquidity, "not_requested");
    assert!(
        r.facts.iter().any(|f|matches!(f,Fact::VolumeSpike{ratio,prior_median_usd,..} if ratio=="3.0000" && prior_median_usd=="100"))
    );
    assert!(
        r.facts
            .iter()
            .any(|f| matches!(f,Fact::LargeObservedTrade{volume_usd,..} if volume_usd=="10000"))
    );
    assert_eq!(r.price.unwrap().change_percent.as_deref(), Some("10.0000"));
}
#[test]
fn missing_hours_and_zero_baseline_do_not_generate_volume_claims() {
    let mut w = window();
    w.replay.candles.remove(5);
    w.seal();
    let r = analyze(&w, WSOL).unwrap();
    assert_eq!(
        r.coverage.missing_hours,
        vec![w.replay.starts_at + 5 * HOUR]
    );
    assert!(
        r.facts
            .iter()
            .all(|f| !matches!(f, Fact::VolumeSpike { .. }))
    );
    let mut w = window();
    for c in w.replay.candles.iter_mut().take(12) {
        c.volume = "0".into();
    }
    w.seal();
    let r = analyze(&w, WSOL).unwrap();
    assert!(
        r.facts
            .iter()
            .all(|f| !matches!(f, Fact::VolumeSpike { .. }))
    );
}
#[test]
fn rejects_mint_hash_open_and_duplicate_records() {
    let mut w = window();
    assert_eq!(analyze(&w, USDC_MINT).unwrap_err(), Invalid::Identity);
    w.replay.candles[0].volume = "3".into();
    assert_eq!(analyze(&w, WSOL).unwrap_err(), Invalid::Hash);
    let mut w = window();
    w.replay.candles[0].at = w.replay.ends_at;
    w.seal();
    assert_eq!(analyze(&w, WSOL).unwrap_err(), Invalid::Records);
    let mut w = window();
    w.replay.candles[1].at = w.replay.candles[0].at;
    w.seal();
    assert_eq!(analyze(&w, WSOL).unwrap_err(), Invalid::Records);
}
#[test]
fn subthreshold_precision_and_input_order_cannot_change_meaning() {
    let mut w = window();
    w.replay.candles[12].volume = "299.99999999999999999999".into();
    w.replay.events[0].volume = "9999.999999999999999999999".into();
    w.seal();
    assert!(
        analyze(&w, WSOL)
            .unwrap()
            .facts
            .iter()
            .all(|f| matches!(f, Fact::PriceMove { .. }))
    );
    w.replay.candles[12].volume = "300".into();
    w.seal();
    let hash = analyze(&w, WSOL).unwrap().report_hash;
    w.replay.collected_at += 10;
    assert_eq!(hash, analyze(&w, WSOL).unwrap().report_hash);
}
#[test]
fn malformed_candles_and_mixed_fixture_live_are_rejected() {
    for value in ["NaN", "-1", "1e50", "00.1"] {
        let mut w = window();
        w.replay.candles[0].volume = value.into();
        w.seal();
        assert_eq!(analyze(&w, WSOL).unwrap_err(), Invalid::Records);
    }
    let mut w = window();
    w.price_mint = "fixture:A".into();
    w.seal();
    assert!(analyze(&w, "fixture:A").is_err());
}

#[test]
fn exact_even_median_small_prices_and_negative_span_are_preserved() {
    let mut w = window();
    for (i, c) in w.replay.candles.iter_mut().enumerate() {
        c.open = "0.00000001".into();
        c.high = "0.00000002".into();
        c.low = "0.000000005".into();
        c.close = "0.000000005".into();
        c.volume = if i < 6 {
            "100".into()
        } else if i < 12 {
            "101".into()
        } else if i == 12 {
            "301.5".into()
        } else {
            "100".into()
        };
    }
    w.seal();
    let r = analyze(&w, WSOL).unwrap();
    assert!(r.facts.iter().any(|f|matches!(f,Fact::VolumeSpike{prior_median_usd,ratio,..} if prior_median_usd=="100.5" && ratio=="3.0000")));
    assert_eq!(r.price.unwrap().change_percent.as_deref(), Some("-50.0000"));
}
#[test]
fn empty_history_retains_unknowns_and_rejects_bad_trade_identity() {
    let mut w = window();
    w.replay.candles.clear();
    w.replay.events.clear();
    w.trade_coverage = TradeCoverage::Unavailable;
    w.seal();
    let r = analyze(&w, WSOL).unwrap();
    assert!(r.price.is_none() && r.facts.is_empty());
    assert_eq!(r.coverage.missing_hours.len(), 24);
    let mut w = window();
    w.replay.events[0].from_mint = USDC_MINT.into();
    w.seal();
    assert_eq!(analyze(&w, WSOL).unwrap_err(), Invalid::Records);
}

#[test]
fn derived_hash_detects_changed_results_and_extreme_timestamp_is_rejected() {
    let mut r = analyze(&window(), WSOL).unwrap();
    assert!(r.has_valid_hash());
    r.coverage.returned_trades += 1;
    assert!(!r.has_valid_hash());
    let mut w = window();
    w.replay.candles[0].at = i64::MAX;
    w.seal();
    assert_eq!(analyze(&w, WSOL).unwrap_err(), Invalid::Records);
}

#[test]
fn reported_swap_direction_is_relative_to_the_requested_mint() {
    let mut w = window();
    w.replay.events[0].kind = "buy".into(); // source labels the other side of a pool
    w.seal();
    let r = analyze(&w, WSOL).unwrap();
    assert!(
        r.facts
            .iter()
            .any(|f| matches!(f,Fact::LargeObservedTrade{direction,..} if direction=="sell"))
    );
}

#[test]
fn regression_short_window_uses_pre_window_volume_baseline() {
    let mut w = window();
    let original = w.replay.starts_at;
    w.replay.starts_at += 12 * HOUR;
    w.replay.ends_at = original + 18 * HOUR;
    w.replay.expected_buckets = 6;
    w.replay.candles.truncate(18);
    w.replay.events.clear();
    w.seal();
    let result = analyze(&w, WSOL);
    assert!(
        result.is_ok(),
        "twelve closed pre-window hours must be accepted as baseline"
    );
    let story = result.unwrap();
    assert_eq!(story.coverage.observed_hours, 6);
    assert_eq!(
        story.candles.len(),
        6,
        "baseline must not appear inside the visible chart"
    );
    assert!(story.facts.iter().any(
        |f| matches!(f,Fact::VolumeSpike{bucket_start,..} if *bucket_start==w.replay.starts_at)
    ));
}

#[test]
fn regression_timeline_includes_price_moves_and_every_large_reported_swap() {
    let mut w = window();
    w.replay.candles[3].high = "20".into();
    w.replay.candles[3].close = "20".into();
    let mut second = w.replay.events[0].clone();
    second.id = "unit-second".into();
    second.at += 60;
    second.volume = "12000".into();
    w.replay.events.push(second);
    w.seal();
    let story = analyze(&w, WSOL).unwrap();
    let serialized = serde_json::to_value(&story).unwrap();
    assert!(
        serialized["facts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["kind"] == "price_move"),
        "a20percent+hour needs price evidence"
    );
    assert_eq!(
        story
            .facts
            .iter()
            .filter(|f| matches!(f, Fact::LargeObservedTrade { .. }))
            .count(),
        2,
        "every qualifying returned swap must remain inspectable"
    );
}
#[test]
fn regression_activity_is_explicitly_a_returned_trade_sample() {
    let w = window();
    let story = analyze(&w, WSOL).unwrap();
    let data = serde_json::to_value(&story).unwrap();
    assert!(
        data["sampleActivity"].is_array(),
        "sampled buy/sell activity must be exposed without claiming a full-market total"
    );
    assert_eq!(data["sampleActivity"][0]["sellCount"], 1);
    assert_eq!(data["sampleActivity"][0]["sellVolumeUsd"], "10000");
    assert_eq!(data["sampleActivity"][0]["netBuyVolumeUsd"], "-10000");
}
