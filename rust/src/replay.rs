use crate::{
    domain::Mode,
    market::{MarketClient, MarketError, decimal},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
pub const HOUR: i64 = 3600;
#[cfg(test)]
pub const PROBE_POOL: &str = "47hq28mcL7q5GhBg7epyGF2dnuJd4MKFt8QhT7CzYUp4";
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Candle {
    pub at: i64,
    pub open: String,
    pub high: String,
    pub low: String,
    pub close: String,
    pub volume: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Trade {
    pub id: String,
    pub at: i64,
    pub signature: Option<String>,
    pub kind: String,
    pub from_mint: String,
    pub to_mint: String,
    pub from_amount: String,
    pub to_amount: String,
    pub volume: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Case {
    pub id: String,
    pub mode: Mode,
    pub title: String,
    pub pool: String,
    pub starts_at: i64,
    pub ends_at: i64,
    pub collected_at: i64,
    pub candles: Vec<Candle>,
    pub events: Vec<Trade>,
    pub expected_buckets: usize,
    pub trades_bounded: bool,
    pub source: Option<String>,
}

impl Case {
    pub fn visible_events(&self, at: i64) -> impl Iterator<Item = &Trade> {
        self.events.iter().filter(move |trade| trade.at <= at)
    }

    pub fn visible_candles(&self, at: i64) -> impl Iterator<Item = &Candle> {
        self.candles
            .iter()
            .filter(move |candle| candle.at + HOUR <= at)
    }
}

fn json_number_decimal(number: &serde_json::Number) -> Option<String> {
    let text = number.to_string();
    let Some((coefficient, power)) = text.split_once(['e', 'E']) else {
        return decimal(&Value::String(text));
    };
    let exponent = power.parse::<i32>().ok()?;
    if !(-128..=128).contains(&exponent) {
        return None;
    }
    let (whole, fraction) = coefficient.split_once('.').unwrap_or((coefficient, ""));
    if !whole
        .bytes()
        .chain(fraction.bytes())
        .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let digits = format!("{whole}{fraction}");
    let scale = fraction.len() as i32 - exponent;
    let value = if scale <= 0 {
        if digits.len() + (-scale) as usize > 128 {
            return None;
        }
        format!("{digits}{}", "0".repeat((-scale) as usize))
    } else {
        let scale = scale as usize;
        if scale + 2 > 128 {
            return None;
        }
        let padded = format!("{digits:0>width$}", width = scale + 1);
        let at = padded.len() - scale;
        format!("{}.{}", &padded[..at], &padded[at..])
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    };
    decimal(&Value::String(value))
}

fn parse_candles(raw: &Value, collected: i64) -> Result<Vec<Candle>, MarketError> {
    let rows = raw
        .pointer("/data/attributes/ohlcv_list")
        .and_then(Value::as_array)
        .ok_or(MarketError::Schema)?;
    let mut result = BTreeMap::new();
    for row in rows {
        let Some(items) = row.as_array().filter(|items| items.len() == 6) else {
            continue;
        };
        let Some(at) = items[0]
            .as_i64()
            .filter(|at| *at > 0 && *at % HOUR == 0 && *at <= collected.saturating_sub(HOUR))
        else {
            continue;
        };
        let Some(values) = items[1..]
            .iter()
            .map(|value| match value {
                Value::Number(number) => json_number_decimal(number),
                _ => decimal(value),
            })
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        // JSON numbers retain their lexical decimal through serde_json. Compare
        // bounded integer scales here too, before a row can enter the history.
        let Some(numbers) = values
            .iter()
            .map(|v| crate::decimal::decimal_parts(v))
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        let scale = numbers.iter().map(|(_, scale)| *scale).max().unwrap_or(0);
        let aligned: Vec<_> = numbers
            .into_iter()
            .map(|(units, own_scale)| {
                units * num_bigint::BigUint::from(10u8).pow(scale - own_scale)
            })
            .collect();
        let [open, high, low, close, volume]: [num_bigint::BigUint; 5] =
            aligned.try_into().map_err(|_| MarketError::Schema)?;
        if low == num_bigint::BigUint::ZERO
            || volume == num_bigint::BigUint::ZERO
            || low > open
            || low > close
            || high < open
            || high < close
        {
            continue;
        }
        let [open, high, low, close, volume]: [String; 5] =
            values.try_into().map_err(|_| MarketError::Schema)?;
        if result
            .insert(
                at,
                Candle {
                    at,
                    open,
                    high,
                    low,
                    close,
                    volume,
                },
            )
            .is_some()
        {
            return Err(MarketError::Schema);
        }
    }
    Ok(result.into_values().collect())
}

pub fn valid_signature(value: &str) -> bool {
    value.len() <= 88
        && bs58::decode(value)
            .into_vec()
            .is_ok_and(|bytes| bytes.len() == 64)
}

fn trade(row: &Value, mints: [&str; 2]) -> Option<Trade> {
    let id = row.get("id")?.as_str()?.strip_prefix("solana_")?;
    if id.is_empty() || id.len() > 192 || row.get("type")?.as_str()? != "trade" {
        return None;
    }
    let fields = row.get("attributes")?;
    let get = |name| fields.get(name)?.as_str();
    let at = DateTime::parse_from_rfc3339(get("block_timestamp")?)
        .ok()?
        .timestamp();
    let from = get("from_token_address")?;
    let to = get("to_token_address")?;
    let kind = get("kind")?;
    if from == to
        || !mints.contains(&from)
        || !mints.contains(&to)
        || !matches!(kind, "buy" | "sell")
    {
        return None;
    }
    let signature = get("tx_hash")
        .filter(|value| valid_signature(value))
        .map(str::to_owned);
    Some(Trade {
        id: id.into(),
        at,
        signature,
        kind: kind.into(),
        from_mint: from.into(),
        to_mint: to.into(),
        from_amount: decimal(fields.get("from_token_amount")?)?,
        to_amount: decimal(fields.get("to_token_amount")?)?,
        volume: decimal(fields.get("volume_in_usd")?)?,
    })
}

pub(crate) fn merge_trades(
    events: &mut BTreeMap<String, Trade>,
    raw: &Value,
    start: i64,
    end: i64,
    mints: [&str; 2],
) -> Result<bool, MarketError> {
    let rows = raw
        .get("data")
        .and_then(Value::as_array)
        .filter(|rows| rows.len() <= 300)
        .ok_or(MarketError::Schema)?;
    let mut valid = true;
    for row in rows {
        if row
            .pointer("/attributes/is_anomalous")
            .and_then(Value::as_bool)
            == Some(true)
        {
            continue;
        }
        let Some(event) = trade(row, mints) else {
            valid = false;
            continue;
        };
        if !(start..end).contains(&event.at) {
            continue;
        }
        if events
            .get(&event.id)
            .is_some_and(|previous| previous != &event)
        {
            return Err(MarketError::Schema);
        }
        events.entry(event.id.clone()).or_insert(event);
    }
    Ok(valid)
}

enum TradePage<'a> {
    Next(&'a str),
    Complete,
    Incomplete,
}

fn next_trade_page<'a>(page: &'a Value, seen: &mut HashSet<String>) -> TradePage<'a> {
    match page.pointer("/meta/next_cursor") {
        Some(Value::Null) => TradePage::Complete,
        Some(Value::String(cursor))
            if !cursor.is_empty() && cursor.len() <= 2048 && seen.insert(cursor.clone()) =>
        {
            TradePage::Next(cursor)
        }
        _ => TradePage::Incomplete,
    }
}

pub(crate) fn window_candles(
    raw: &Value,
    window: &crate::history::Window,
    mints: [&str; 2],
    collected: i64,
) -> Result<(String, Vec<Candle>), MarketError> {
    let base = raw
        .pointer("/meta/base/address")
        .and_then(Value::as_str)
        .ok_or(MarketError::Schema)?;
    let quote = raw
        .pointer("/meta/quote/address")
        .and_then(Value::as_str)
        .ok_or(MarketError::Schema)?;
    if base == quote || !mints.contains(&base) || !mints.contains(&quote) {
        return Err(MarketError::Schema);
    }
    let candles = parse_candles(raw, collected.min(window.end))?
        .into_iter()
        .filter(|candle| candle.at >= window.start.saturating_sub(12 * HOUR))
        .collect();
    Ok((base.to_owned(), candles))
}

pub(crate) async fn observe_mint_window(
    market: &mut MarketClient,
    window: &crate::history::Window,
    mints: [&str; 2],
    mint: &str,
) -> Result<crate::history::HistoricalWindow, MarketError> {
    if !mints.contains(&mint) || !crate::domain::is_solana_address(mint) {
        return Err(MarketError::Schema);
    }
    observe_window_for(market, window, mints, mint).await
}
async fn observe_window_for(
    market: &mut MarketClient,
    window: &crate::history::Window,
    mints: [&str; 2],
    requested_mint: &str,
) -> Result<crate::history::HistoricalWindow, MarketError> {
    use crate::history::{HistoricalWindow, TradeCoverage};

    let collected = Utc::now().timestamp();
    let hours = ((window.end - window.start) / HOUR) as u16;
    let raw = market
        .mint_candles(&window.pool, requested_mint, hours + 12, window.end - 1)
        .await?;
    let (price_mint, candles) = window_candles(&raw, window, mints, collected)?;
    if requested_mint != price_mint {
        return Err(MarketError::Schema);
    }
    let iso = |value| {
        DateTime::from_timestamp(value, 0)
            .map(|time| time.format("%Y-%m-%dT%H:%M").to_string())
            .ok_or(MarketError::Schema)
    };
    let from = iso(window.start)?;
    let to = iso(window.end)?;
    let mut events = BTreeMap::new();
    let mut seen = HashSet::new();
    let mut cursor = None;
    let mut trade_coverage = TradeCoverage::Unavailable;
    let mut valid_trades = true;
    for _ in 0..2 {
        let page = tokio::time::timeout(
            std::time::Duration::from_secs(8),
            market.trades(&window.pool, Some((&from, &to)), cursor.as_deref()),
        )
        .await;
        let Ok(Ok(page)) = page else { break };
        let Ok(valid) = merge_trades(&mut events, &page, window.start, window.end, mints) else {
            trade_coverage = TradeCoverage::Partial;
            break;
        };
        valid_trades &= valid;
        trade_coverage = TradeCoverage::Partial;
        match next_trade_page(&page, &mut seen) {
            TradePage::Complete => {
                if valid_trades {
                    trade_coverage = TradeCoverage::Complete;
                }
                break;
            }
            TradePage::Next(value) => cursor = Some(value.to_owned()),
            TradePage::Incomplete => break,
        }
    }
    let mut events: Vec<_> = events.into_values().collect();
    events.sort_by(|a, b| (a.at, &a.id).cmp(&(b.at, &b.id)));

    let mut result = HistoricalWindow {
        replay: Case {
            id: String::new(),
            mode: Mode::Live,
            title: "Observed CoinGecko pool history".into(),
            pool: window.pool.clone(),
            starts_at: window.start,
            ends_at: window.end,
            collected_at: collected,
            candles,
            events,
            expected_buckets: usize::from(hours),
            trades_bounded: trade_coverage != TradeCoverage::Complete,
            source: Some(format!(
                "https://www.geckoterminal.com/solana/pools/{}",
                window.pool
            )),
        },
        price_mint,
        trade_coverage,
        observation_hash: String::new(),
    };
    result.seal();
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn regression_scientific_json_price_numbers_remain_observed_candles() {
        let at = 500000 * HOUR;
        let raw = serde_json::json!({"data":{"attributes":{"ohlcv_list":[[at,1e-12,2e-12,1e-12,2e-12,10]]}}});
        let rows = parse_candles(&raw, at + HOUR).unwrap();
        assert_eq!(
            rows.len(),
            1,
            "legitimate tiny JSON prices must not disappear as missing data"
        );
        assert_eq!(rows[0].open, "0.000000000001");
        assert_eq!(rows[0].close, "0.000000000002");
    }
    #[test]
    fn candle_parser_skips_open_padded_invalid_and_duplicate_hours() {
        let at = 500000 * HOUR;
        let collected = at + 3 * HOUR;
        let raw = json!({"data":{"attributes":{"ohlcv_list":[[at,1,2,1,2,10],[at+HOUR,1,1,1,1,0],[at+2*HOUR,3,2,3,3,10],[at+3*HOUR,1,2,1,2,10]]}}});
        let rows = parse_candles(&raw, collected).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].at, at);
        let dup = json!({"data":{"attributes":{"ohlcv_list":[[at,1,2,1,2,10],[at,1,2,1,2,10]]}}});
        assert!(parse_candles(&dup, collected).is_err());
    }
    #[test]
    fn provider_mint_metadata_must_match_both_pool_sides() {
        let at = 500000 * HOUR;
        let w = crate::history::Window {
            pool: PROBE_POOL.into(),
            start: at,
            end: at + HOUR,
        };
        let raw = json!({"meta":{"base":{"address":crate::domain::WSOL},"quote":{"address":crate::domain::USDC_MINT}},"data":{"attributes":{"ohlcv_list":[[at,1,2,1,2,10]]}}});
        assert!(
            window_candles(
                &raw,
                &w,
                [crate::domain::WSOL, crate::domain::USDC_MINT],
                at + HOUR
            )
            .is_ok()
        );
        assert!(
            window_candles(&raw, &w, [PROBE_POOL, crate::domain::USDC_MINT], at + HOUR).is_err()
        );
    }
}

#[cfg(test)]
mod precision_tests {
    use super::*;
    use crate::{
        history::{HistoricalWindow, TradeCoverage},
        token_story::{self, Fact},
    };

    // Synthetic adapter fixtures only; never fetched or substituted into live reports.
    fn story_from_rows(rows: Vec<String>, start: i64) -> token_story::Story {
        let text = format!(
            r#"{{"data":{{"attributes":{{"ohlcv_list":[{}]}}}}}}"#,
            rows.join(",")
        );
        let raw: Value = serde_json::from_str(&text).unwrap();
        let mut window = HistoricalWindow {
            replay: Case {
                id: "p1-synthetic".into(),
                mode: Mode::Live,
                title: "Synthetic precision regression".into(),
                pool: PROBE_POOL.into(),
                starts_at: start,
                ends_at: start + HOUR,
                collected_at: start + HOUR,
                candles: parse_candles(&raw, start + HOUR).unwrap(),
                events: vec![],
                expected_buckets: 1,
                trades_bounded: true,
                source: None,
            },
            price_mint: crate::domain::WSOL.into(),
            trade_coverage: TradeCoverage::Unavailable,
            observation_hash: String::new(),
        };
        window.seal();
        token_story::analyze(&window, crate::domain::WSOL).unwrap()
    }

    #[test]
    fn p1_numeric_and_string_inputs_have_identical_exact_report_hashes() {
        let numeric = story_from_rows(
            vec!["[1800000000,1.0000000000000001,2,0.5,1.1,10]".into()],
            1800000000,
        );
        let strings = story_from_rows(
            vec![r#"[1800000000,"1.0000000000000001","2","0.5","1.1","10"]"#.into()],
            1800000000,
        );
        assert_eq!(numeric.report_hash, strings.report_hash);
        assert_eq!(numeric.observation_hash, strings.observation_hash);
        assert_eq!(numeric.facts, strings.facts);
    }

    #[test]
    fn p1_regression_numeric_prices_retain_lexical_precision() {
        let raw: Value = serde_json::from_str(r#"{"data":{"attributes":{"ohlcv_list":[[1800000000,1.0000000000000001,1.1000000000000001,0.9,1.1000000000000001,9007199254740993.1]]}}}"#).unwrap();
        let rows = parse_candles(&raw, 1800003600).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].open, "1.0000000000000001");
        assert_eq!(rows[0].close, "1.1000000000000001");
        assert_eq!(rows[0].volume, "9007199254740993.1");
    }

    #[test]
    fn p1_regression_price_threshold_is_exact_through_numeric_adapter() {
        for (open, close, expected) in [
            ("1.0000000000000001", "1.1", false),
            ("1", "1.09999999999999999", false),
            ("1", "1.1", true),
            ("1", "1.10000000000000001", true),
            ("1", "0.90000000000000001", false),
            ("1", "0.9", true),
            ("1", "0.89999999999999999", true),
        ] {
            let story = story_from_rows(
                vec![format!("[1800000000,{open},2,0.5,{close},10]")],
                1800000000,
            );
            assert_eq!(
                story
                    .facts
                    .iter()
                    .any(|f| matches!(f, Fact::PriceMove { .. })),
                expected,
                "exact threshold for open={open}, close={close}"
            );
        }
    }

    #[test]
    fn p1_regression_volume_threshold_is_exact_through_numeric_adapter() {
        let start = 1800000000;
        for (prior, current, expected) in [
            ("1.0000000000000001", "3", false),
            ("1", "2.99999999999999999", false),
            ("1", "3", true),
            ("1", "3.00000000000000001", true),
        ] {
            let mut rows: Vec<_> = (1..=12)
                .map(|i| format!("[{},1,1,1,1,{prior}]", start - i * HOUR))
                .collect();
            rows.push(format!("[{start},1,1,1,1,{current}]"));
            let story = story_from_rows(rows, start);
            assert_eq!(story.coverage.volume_evaluated_hours, 1);
            assert_eq!(
                story
                    .facts
                    .iter()
                    .any(|f| matches!(f, Fact::VolumeSpike { .. })),
                expected,
                "exact volume threshold for prior={prior}, current={current}"
            );
        }
    }

    #[test]
    fn p1_regression_ohlc_geometry_rejects_sub_f64_differences() {
        for row in [
            "[1800000000,1.0000000000000001,1,0.9,1,10]",
            "[1800000000,1,2,1.0000000000000001,1.1,10]",
        ] {
            let text = format!(r#"{{"data":{{"attributes":{{"ohlcv_list":[{row}]}}}}}}"#);
            assert!(
                parse_candles(&serde_json::from_str(&text).unwrap(), 1800003600)
                    .unwrap()
                    .is_empty(),
                "invalid exact OHLC must stay missing, not round into validity: {row}"
            );
        }
    }

    #[test]
    fn p1_regression_scientific_numbers_remain_exact_and_bounded() {
        let raw: Value = serde_json::from_str(r#"{"data":{"attributes":{"ohlcv_list":[[1800000000,1.234567890123456789e-18,2e-18,1e-20,1.5e-18,10]]}}}"#).unwrap();
        let rows = parse_candles(&raw, 1800003600).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].open, "0.000000000000000001234567890123456789");
        for (input, accepted) in [
            ("1e-126", true),
            ("1e-127", false),
            ("1e127", true),
            ("1e128", false),
            ("-1", false),
        ] {
            let value: Value = serde_json::from_str(input).unwrap();
            assert_eq!(
                json_number_decimal(value.as_number().unwrap()).is_some(),
                accepted,
                "input={input}"
            );
        }
    }
}
