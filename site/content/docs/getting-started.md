+++
title = "Getting started"
description = "Get a token, install entsoe, and fetch your first day-ahead prices in five minutes."
weight = 10
+++

## Get a token

The platform's API needs a security token, one per registered user:

1. Register on [transparency.entsoe.eu](https://transparency.entsoe.eu).
2. Email `transparency@entsoe.eu` with the subject "Restful API access".
3. The token appears under *My account settings → Web Api Security Token*.

Keep it out of your code: set it as `ENTSOE_TOKEN`.

## Install

entsoe needs Rust 1.86 or newer.

```sh
cargo add entsoe --features client
cargo add tokio --features macros,rt-multi-thread
```

Without the `client` feature, the crate does no I/O; see
[Reading answers](@/docs/reading.md) for using your own HTTP stack.

## Fetch prices

```rust
use entsoe::{Area, Client, Query, TimeRange};
use entsoe::jiff::civil::date;

#[tokio::main]
async fn main() -> Result<(), entsoe::Error> {
    let client = Client::from_env()?;
    let day = TimeRange::market_day(date(2026, 12, 5));
    for series in client.fetch(&Query::day_ahead_prices(Area::DE_LU, day)).await? {
        println!("{:?} at {:?}", series.measure, series.resolution());
        for p in series.points() {
            println!("{} {}", p.start, p.value);
        }
    }
    println!("{}", entsoe::ATTRIBUTION);
    Ok(())
}
```

`TimeRange::market_day` is the day in Central European Time: 23, 24 or 25 hours, starting at
23:00 or 22:00 UTC. The answer is the day-ahead coupling's price series for the day, 96 points
at `PT15M` (92 or 100 on the days summer time starts or ends), each with its start, its end and
its value as a `Decimal` in EUR/MWH.

The repository has this as an example:

```sh
ENTSOE_TOKEN=… cargo run --example prices --features client -- DE_LU 2026-12-05
```

## Load and generation over a longer range

```rust
let january = TimeRange::market_days(date(2026, 1, 1), date(2026, 1, 31));
let load = client.fetch(&Query::actual_load(Area::FR, january)).await?;
let generation = client.fetch(&Query::generation_per_type(Area::FR, january)).await?;
for s in &generation {
    println!("{:?} {:?}: {} points", s.psr_type, s.flow(), s.points().count());
}
```

A month of generation is one or two requests (the platform counts months in UTC); the client
sends them one after another and joins each production type's series.

## When something goes wrong

`fetch` returns `entsoe::Error`. The common cases:

| What | Error |
|---|---|
| no data for the range | not an error: an empty list |
| wrong or missing token | `Error::Refused`, `error.refusal() == Some(&Refusal::Unauthorized)` |
| too many requests, a ban | `Error::Refused` with `Refusal::RateLimited { until }` |
| a parameter the item does not take | `Error::Refused` with `Refusal::InvalidQuery` or `Other`, and the platform's text |
| a network failure after the retries | `Error::Http` |

Errors never contain the token.

## Next

- [Queries](@/docs/queries.md): areas, ranges, every constructor, raw queries.
- [The client](@/docs/client.md): what `fetch` does, and its settings.
- [Schedules](@/docs/schedules.md): write the ESS schedule a balancing group sends its TSO.
- [Glossary](@/docs/glossary.md): bidding zone, market day, EIC, curve types and the rest.
