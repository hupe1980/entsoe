```rust
use entsoe::{Area, Client, Query, TimeRange};
use entsoe::jiff::civil::date;

let client = Client::from_env()?; // ENTSOE_TOKEN
let day = TimeRange::market_day(date(2026, 12, 5));
let query = Query::day_ahead_prices(Area::DE_LU, day);
for series in client.fetch(&query).await? {
    for p in series.points() {
        println!("{} {}", p.start, p.value);
    }
}
```
