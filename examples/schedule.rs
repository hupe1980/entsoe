//! One day's ESS 2.3 schedule of an internal trade, written to stdout.
//!
//! ```sh
//! cargo run --example schedule --features schedule -- 2026-10-25
//! ```

use entsoe::jiff::{Timestamp, civil::Date};
use entsoe::schedule::{Quantity, ScheduleMessage, TradeSeries, delivery_window};
use entsoe::{Eic, Resolution};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let day: Date = std::env::args().nth(1).as_deref().unwrap_or("2026-10-25").parse()?;
    let quarter_hours = Resolution::PT15M.count(delivery_window(day)?).ok_or("no quarter hours")?;
    let sender: Eic = "11XSUEDWESTSTRO8".parse()?;
    let message = ScheduleMessage {
        id: "Example".into(),
        revision: 1,
        sender,
        receiver: "10XDE-EON-NETZ-C".parse()?,
        area: "10YDE-EON------1".parse()?,
        day,
        created_at: Timestamp::now(),
        series: vec![TradeSeries {
            id: "Sale".into(),
            revision: 1,
            delivering: sender,
            receiving: "11XENERGIE2----H".parse()?,
            quantities: vec![Quantity::from_kw(1_500)?; usize::try_from(quarter_hours)?],
        }],
    };
    print!("{}", message.to_xml()?);
    Ok(())
}
