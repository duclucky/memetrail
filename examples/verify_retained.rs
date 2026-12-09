use memetrail::{history::HistoricalWindow, token_story};
use serde_json::{Value, json};
use std::io::{self, Read};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut input = String::new();
    io::stdin()
        .take(10 * 1024 * 1024)
        .read_to_string(&mut input)?;
    let rows: Vec<Value> = serde_json::from_str(&input)?;
    let mut out = vec![];
    for row in rows {
        let window: HistoricalWindow = serde_json::from_value(row["window"].clone())?;
        let story = token_story::analyze(&window, &window.price_mint)
            .map_err(|_| "invalid observations")?;
        if story.report_hash
            != row["expectedReportHash"]
                .as_str()
                .ok_or("missing expected hash")?
        {
            return Err("report compatibility mismatch".into());
        }
        out.push(json!({"mint":story.mint,"candles":story.coverage.observed_hours,"facts":story.facts.len(),"hash":story.report_hash,"compatible":true}));
    }
    println!("{}", serde_json::to_string(&out)?);
    Ok(())
}
