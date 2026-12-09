//! Deterministic, source-linked observations; no inferred causes or trading advice.
use crate::{
    domain::Mode,
    history::{HistoricalWindow, TradeCoverage},
    replay::Candle,
};
use num_bigint::BigUint;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{cmp::Ordering, collections::HashSet};

pub const VERSION: &str = "token-story/2";

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Coverage {
    pub expected_hours: usize,
    pub observed_hours: usize,
    pub missing_hours: Vec<i64>,
    pub trade_coverage: TradeCoverage,
    pub returned_trades: usize,
    pub liquidity: String,
    pub volume_evaluated_hours: usize,
    pub baseline_unavailable_hours: Vec<i64>,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PriceSpan {
    pub first_hour: i64,
    pub last_closed_at: i64,
    pub open_usd: String,
    pub close_usd: String,
    pub change_percent: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum Fact {
    PriceMove {
        at: i64,
        bucket_start: i64,
        open_usd: String,
        close_usd: String,
        change_percent: String,
    },
    VolumeSpike {
        at: i64,
        bucket_start: i64,
        volume_usd: String,
        prior_median_usd: String,
        ratio: String,
        baseline_start: i64,
    },
    LargeObservedTrade {
        trade_id: String,
        at: i64,
        volume_usd: String,
        signature: Option<String>,
        direction: String,
        from_mint: String,
        to_mint: String,
    },
}
impl Fact {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::PriceMove { .. } => "price_move",
            Self::VolumeSpike { .. } => "volume_spike",
            Self::LargeObservedTrade { .. } => "large_observed_trade",
        }
    }
    pub fn event_id(&self, mint: &str, pool: &str) -> String {
        crate::domain::sha256(
            serde_json::to_vec(&(VERSION, mint, pool, self)).expect("typed event"),
        )
    }
    pub fn at(&self) -> i64 {
        match self {
            Self::PriceMove { at, .. }
            | Self::VolumeSpike { at, .. }
            | Self::LargeObservedTrade { at, .. } => *at,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SampleActivity {
    pub at: i64,
    pub trade_count: usize,
    pub buy_count: usize,
    pub sell_count: usize,
    pub buy_volume_usd: String,
    pub sell_volume_usd: String,
    pub net_buy_volume_usd: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Story {
    pub schema_version: String,
    pub report_hash: String,
    pub observation_hash: String,
    pub mode: Mode,
    pub mint: String,
    pub pool: String,
    pub starts_at: i64,
    pub ends_at: i64,
    pub collected_at: i64,
    pub source: String,
    pub coverage: Coverage,
    pub price: Option<PriceSpan>,
    pub facts: Vec<Fact>,
    pub candles: Vec<Candle>,
    pub baseline_candles: Vec<Candle>,
    pub sample_activity: Vec<SampleActivity>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Invalid {
    Identity,
    Window,
    Records,
    Hash,
}

#[derive(Clone)]
struct Decimal {
    units: BigUint,
    scale: u32,
}
impl Decimal {
    fn parse(s: &str) -> Option<Self> {
        let (units, scale) = crate::decimal::decimal_parts(s)?;
        Some(Self { units, scale })
    }
    fn at_scale(&self, scale: u32) -> BigUint {
        &self.units * BigUint::from(10u32).pow(scale - self.scale)
    }
    fn cmp(&self, other: &Self) -> Ordering {
        let scale = self.scale.max(other.scale);
        self.at_scale(scale).cmp(&other.at_scale(scale))
    }
    fn text(&self) -> String {
        let raw = self.units.to_string();
        if self.scale == 0 {
            return raw;
        }
        let digits = format!("{raw:0>width$}", width = self.scale as usize + 1);
        let cut = digits.len() - self.scale as usize;
        let text = format!("{}.{}", &digits[..cut], &digits[cut..]);
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    }
    fn ratio(&self, other: &Self) -> Option<String> {
        if other.units == BigUint::ZERO {
            return None;
        }
        let numerator = &self.units * BigUint::from(10u32).pow(other.scale + 4);
        let denominator = &other.units * BigUint::from(10u32).pow(self.scale);
        Some(fixed_four(numerator / denominator))
    }
}
fn fixed_four(units: BigUint) -> String {
    let s = format!("{:0>5}", units.to_string());
    format!("{}.{}", &s[..s.len() - 4], &s[s.len() - 4..])
}
fn price_change(first: &Decimal, last: &Decimal) -> Option<String> {
    if first.units == BigUint::ZERO {
        return None;
    }
    let scale = first.scale.max(last.scale);
    let (a, b) = (first.at_scale(scale), last.at_scale(scale));
    let (negative, difference) = if b < a {
        (true, &a - &b)
    } else {
        (false, &b - &a)
    };
    let value = difference * 1_000_000u32 / a;
    Some(format!(
        "{}{}",
        if negative && value != BigUint::ZERO {
            "-"
        } else {
            ""
        },
        fixed_four(value)
    ))
}

pub(crate) fn candle_change(c: &Candle) -> Option<String> {
    price_change(&Decimal::parse(&c.open)?, &Decimal::parse(&c.close)?)
}

fn activity(trades: &[crate::replay::Trade], mint: &str) -> Vec<SampleActivity> {
    use std::collections::BTreeMap;
    let scale = trades
        .iter()
        .filter_map(|t| Decimal::parse(&t.volume))
        .map(|d| d.scale)
        .max()
        .unwrap_or(0);
    let mut hours: BTreeMap<i64, (usize, usize, BigUint, BigUint)> = BTreeMap::new();
    for t in trades {
        let row = hours
            .entry(t.at.div_euclid(crate::replay::HOUR) * crate::replay::HOUR)
            .or_insert_with(|| (0, 0, BigUint::ZERO, BigUint::ZERO));
        let amount = Decimal::parse(&t.volume)
            .expect("validated")
            .at_scale(scale);
        if t.to_mint == mint {
            row.0 += 1;
            row.2 += amount;
        } else {
            row.1 += 1;
            row.3 += amount;
        }
    }
    hours
        .into_iter()
        .map(|(at, (buy_count, sell_count, buy, sell))| {
            let (sign, units) = if buy < sell {
                ("-", &sell - &buy)
            } else {
                ("", &buy - &sell)
            };
            let net = format!("{sign}{}", Decimal { units, scale }.text());
            SampleActivity {
                at,
                trade_count: buy_count + sell_count,
                buy_count,
                sell_count,
                buy_volume_usd: Decimal { units: buy, scale }.text(),
                sell_volume_usd: Decimal { units: sell, scale }.text(),
                net_buy_volume_usd: net,
            }
        })
        .collect()
}

pub fn analyze(window: &HistoricalWindow, mint: &str) -> Result<Story, Invalid> {
    use crate::replay::HOUR;
    let case = &window.replay;
    if mint != window.price_mint || !case.mode.accepts(mint) || !case.mode.accepts(&case.pool) {
        return Err(Invalid::Identity);
    }
    if case.starts_at <= 0
        || case.ends_at <= case.starts_at
        || case.starts_at % HOUR != 0
        || case.ends_at % HOUR != 0
        || case.ends_at - case.starts_at > 24 * HOUR
        || case.collected_at < case.ends_at
        || case.expected_buckets != (case.ends_at - case.starts_at) as usize / HOUR as usize
    {
        return Err(Invalid::Window);
    }
    let mut sealed = window.clone();
    sealed.seal();
    if sealed.observation_hash != window.observation_hash {
        return Err(Invalid::Hash);
    }
    let mut candles = case.candles.clone();
    candles.sort_by_key(|c| c.at);
    if candles.len() > case.expected_buckets + 12
        || case.events.len() > 200
        || candles.windows(2).any(|pair| pair[0].at == pair[1].at)
    {
        return Err(Invalid::Records);
    }
    let mut volumes = Vec::with_capacity(candles.len());
    for c in &candles {
        if c.at < case.starts_at.saturating_sub(12 * HOUR)
            || c.at.checked_add(HOUR).is_none_or(|end| end > case.ends_at)
            || c.at % HOUR != 0
        {
            return Err(Invalid::Records);
        }
        let numbers = [&c.open, &c.high, &c.low, &c.close, &c.volume].map(|s| Decimal::parse(s));
        let [Some(open), Some(high), Some(low), Some(close), Some(volume)] = numbers else {
            return Err(Invalid::Records);
        };
        if low.units == BigUint::ZERO
            || low.cmp(&open).is_gt()
            || low.cmp(&close).is_gt()
            || high.cmp(&open).is_lt()
            || high.cmp(&close).is_lt()
        {
            return Err(Invalid::Records);
        }
        volumes.push(volume);
    }
    let mut ids = HashSet::new();
    let mut large_trades = Vec::new();
    for t in &case.events {
        let volume = Decimal::parse(&t.volume).ok_or(Invalid::Records)?;
        if t.at < case.starts_at
            || t.at >= case.ends_at
            || !ids.insert(&t.id)
            || t.id.is_empty()
            || t.from_mint != mint && t.to_mint != mint
            || t.from_mint == t.to_mint
            || !case.mode.accepts(&t.from_mint)
            || !case.mode.accepts(&t.to_mint)
            || !matches!(t.kind.as_str(), "buy" | "sell")
            || Decimal::parse(&t.from_amount).is_none()
            || Decimal::parse(&t.to_amount).is_none()
            || t.signature
                .as_deref()
                .is_some_and(|s| !crate::replay::valid_signature(s))
        {
            return Err(Invalid::Records);
        }
        if !volume
            .cmp(&Decimal {
                units: BigUint::from(10000u32),
                scale: 0,
            })
            .is_lt()
        {
            large_trades.push(t);
        }
    }
    let mut facts = Vec::new();
    let mut evaluated_hours = HashSet::new();
    for j in 12..candles.len() {
        if candles[j].at < case.starts_at {
            continue;
        }
        let start = candles[j].at - 12 * HOUR;
        if candles[j - 12..=j]
            .iter()
            .enumerate()
            .any(|(i, c)| c.at != start + i as i64 * HOUR)
        {
            continue;
        }
        let scale = volumes[j - 12..j]
            .iter()
            .map(|v| v.scale)
            .max()
            .unwrap_or(0);
        let mut baseline: Vec<_> = volumes[j - 12..j]
            .iter()
            .map(|v| v.at_scale(scale))
            .collect();
        baseline.sort();
        let median = Decimal {
            units: (&baseline[5] + &baseline[6]) * 5u32,
            scale: scale + 1,
        };
        if median.units == BigUint::ZERO {
            continue;
        }
        evaluated_hours.insert(candles[j].at);
        let threshold = Decimal {
            units: &median.units * 3u32,
            scale: median.scale,
        };
        if !volumes[j].cmp(&threshold).is_lt() {
            facts.push(Fact::VolumeSpike {
                at: candles[j].at + HOUR,
                bucket_start: candles[j].at,
                volume_usd: candles[j].volume.clone(),
                prior_median_usd: median.text(),
                ratio: volumes[j].ratio(&median).expect("nonzero median"),
                baseline_start: start,
            });
        }
    }
    for t in large_trades {
        facts.push(Fact::LargeObservedTrade {
            trade_id: t.id.clone(),
            at: t.at,
            volume_usd: t.volume.clone(),
            signature: t.signature.clone(),
            direction: if t.to_mint == mint { "buy" } else { "sell" }.into(),
            from_mint: t.from_mint.clone(),
            to_mint: t.to_mint.clone(),
        });
    }
    for c in candles.iter().filter(|c| c.at >= case.starts_at) {
        let open = Decimal::parse(&c.open).expect("validated");
        let close = Decimal::parse(&c.close).expect("validated");
        let scale = open.scale.max(close.scale);
        let a = open.at_scale(scale);
        let b = close.at_scale(scale);
        let distance = if b >= a { &b - &a } else { &a - &b };
        if a != BigUint::ZERO && &distance * 10u32 >= a {
            facts.push(Fact::PriceMove {
                at: c.at + HOUR,
                bucket_start: c.at,
                open_usd: c.open.clone(),
                close_usd: c.close.clone(),
                change_percent: price_change(&open, &close).expect("nonzero price"),
            });
        }
    }
    facts.sort_by_cached_key(|f| (f.at(), f.kind(), f.event_id(mint, &case.pool)));
    let sample_activity = activity(&case.events, mint);

    let missing_hours = (case.starts_at..case.ends_at)
        .step_by(HOUR as usize)
        .filter(|at| candles.binary_search_by_key(at, |c| c.at).is_err())
        .collect();
    let baseline_candles: Vec<_> = candles
        .iter()
        .filter(|c| c.at < case.starts_at)
        .cloned()
        .collect();
    candles.retain(|c| c.at >= case.starts_at);
    let baseline_unavailable_hours = candles
        .iter()
        .filter(|c| !evaluated_hours.contains(&c.at))
        .map(|c| c.at)
        .collect();
    let price = candles
        .first()
        .zip(candles.last())
        .map(|(first, last)| PriceSpan {
            first_hour: first.at,
            last_closed_at: last.at + HOUR,
            open_usd: first.open.clone(),
            close_usd: last.close.clone(),
            change_percent: price_change(
                &Decimal::parse(&first.open).expect("validated"),
                &Decimal::parse(&last.close).expect("validated"),
            ),
        });
    let mut story = Story {
        schema_version: VERSION.into(),
        report_hash: String::new(),
        observation_hash: window.observation_hash.clone(),
        mode: case.mode,
        mint: mint.into(),
        pool: case.pool.clone(),
        starts_at: case.starts_at,
        ends_at: case.ends_at,
        collected_at: case.collected_at,
        source: format!("https://www.geckoterminal.com/solana/pools/{}", case.pool),
        coverage: Coverage {
            expected_hours: case.expected_buckets,
            observed_hours: candles.len(),
            missing_hours,
            trade_coverage: window.trade_coverage,
            returned_trades: case.events.len(),
            liquidity: "not_requested".into(),
            volume_evaluated_hours: evaluated_hours.len(),
            baseline_unavailable_hours,
        },
        price,
        facts,
        candles,
        baseline_candles,
        sample_activity,
    };
    story.report_hash = story.digest();
    Ok(story)
}

impl Story {
    fn digest(&self) -> String {
        crate::domain::sha256(
            serde_json::to_vec(&(
                &self.schema_version,
                self.mode,
                &self.mint,
                &self.pool,
                self.starts_at,
                self.ends_at,
                &self.observation_hash,
                &self.source,
                &self.coverage,
                &self.price,
                &self.facts,
                &self.candles,
                &self.baseline_candles,
                &self.sample_activity,
            ))
            .expect("typed derived report"),
        )
    }
    pub fn has_valid_hash(&self) -> bool {
        self.report_hash == self.digest()
    }
}

#[cfg(test)]
mod tests;

pub fn observed_volume(candles: &[Candle]) -> String {
    let values: Vec<_> = candles
        .iter()
        .filter_map(|c| Decimal::parse(&c.volume))
        .collect();
    let scale = values.iter().map(|v| v.scale).max().unwrap_or(0);
    Decimal {
        units: values.iter().map(|v| v.at_scale(scale)).sum(),
        scale,
    }
    .text()
}
