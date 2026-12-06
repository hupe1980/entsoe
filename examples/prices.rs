//! Day-ahead prices of one zone and day.
//!
//! ```sh
//! ENTSOE_TOKEN=… cargo run --example prices --features client -- DE_LU 2026-12-05
//! ```

use entsoe::jiff::civil::Date;
use entsoe::{Area, Client, Query, TimeRange};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let area: Area = args.next().as_deref().unwrap_or("DE_LU").parse()?;
    let day: Date = match args.next() {
        Some(d) => d.parse()?,
        None => "2026-12-05".parse()?,
    };
    let client = Client::from_env()?;
    let series = client.fetch(&Query::day_ahead_prices(area, TimeRange::market_day(day))).await?;
    for s in &series {
        let unit = s.measure.map(|m| m.to_string()).unwrap_or_default();
        println!("{} {day}: {} points at {:?}, {unit}", area.name(), s.points().count(), s.resolution());
        for p in s.points() {
            println!("{}  {:>8}", p.start, p.value);
        }
    }
    println!("{}", entsoe::ATTRIBUTION);
    Ok(())
}
