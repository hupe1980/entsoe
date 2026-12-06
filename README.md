# entsoe

European electricity market data for Rust: day-ahead prices, load and generation from the
[ENTSO-E Transparency Platform](https://transparency.entsoe.eu) as exact, interval-correct
series. A sans-IO core you can drive with any HTTP stack, an async client that does the rest,
and a writer for the ESS 2.3 schedules balancing groups send their TSO.

*Not affiliated with or endorsed by ENTSO-E.*

[![crates.io](https://img.shields.io/crates/v/entsoe.svg)](https://crates.io/crates/entsoe)
[![docs.rs](https://docs.rs/entsoe/badge.svg)](https://docs.rs/entsoe)
[![CI](https://github.com/hupe1980/entsoe/actions/workflows/ci.yml/badge.svg)](https://github.com/hupe1980/entsoe/actions/workflows/ci.yml)

```toml
[dependencies]
entsoe = { version = "0.1", features = ["client"] }
```

```rust
use entsoe::{Area, Client, Query, TimeRange};
use entsoe::jiff::civil::date;

let client = Client::from_env()?; // ENTSOE_TOKEN
let day = TimeRange::market_day(date(2026, 12, 5));
for series in client.fetch(&Query::day_ahead_prices(Area::DE_LU, day)).await? {
    for p in series.points() {
        println!("{} {} {}", p.start, p.end, p.value); // 2026-12-04T23:00:00Z 2026-12-04T23:15:00Z 104.90
    }
}
```

A token comes from the platform: register, then ask `transparency@entsoe.eu` for "Restful API
access"; it appears under *My account settings*.

## What you get

- **Every series as published, with its identity.** One query can return several series: DE-LU
  and AT publish the day-ahead coupling (sequence 1) and a second auction (sequence 2); a zone
  can publish 15-, 30- and 60-minute prices side by side; generation comes per production type
  and direction. Each `Series` carries what tells it apart (business type, domains, contract
  type, sequence, production type, resource, unit); nothing is merged by timestamp.
- **Exact values.** `rust_decimal::Decimal`, with the published scale: `104.90` stays `104.90`.
- **Intervals, not timestamps.** Each point has a start and an end in UTC (`jiff::Timestamp`).
  `A03` curves are filled the way the standard says, never across a gap; a gap between Periods
  stays a gap and `Series::gaps()` names it.
- **The range you asked for.** The platform answers in whole market days; the client clips to
  your range and joins the pieces of long ranges back into one series.
- **Errors that say what happened.** No data is an empty list. A refusal is
  `Error::Refused` with the platform's text and a kind (`Unauthorized`, `RateLimited { until }`,
  `PeriodTooLong { max }`, …). A malformed document names the series, Period and position.

## Queries

| Constructor | Data item | Longest period per request |
|---|---|---|
| `Query::day_ahead_prices(area, range)` | 12.1.D, A44; the day-ahead coupling (sequence 1 for DE_LU and AT) | 1 year |
| `Query::actual_load(area, range)` | 6.1.A, A65 | 1 month |
| `Query::generation_per_type(area, range)` | 16.1.B&C, A75; `.psr_type(PsrType::WindOffshore)` for one type | 1 month |
| `Query::raw(document_type, range).param(name, value)` | anything else | 1 year, or `.max_period(…)` |

`TimeRange::market_day(date)` and `market_days(first, last)` give the CET/CEST day without a
time zone database. `Area` has constants for the European bidding zones (`Area::DE_LU`,
`Area::NO2`, `Area::IT_NORD`, …), and any EIC works where an area does.

## Without the client

The client is a convenience. With your own HTTP stack, build the requests, send each with the
token in the `SECURITY_TOKEN` header, and read the answers:

```rust
use entsoe::{xml, Area, Query, TimeRange, TOKEN_HEADER};

let query = Query::actual_load(Area::FR, range);
for request in query.requests() {
    let body = ureq::get(request.url()).header(TOKEN_HEADER, &token).call()?.into_body();
    for series in xml::read(std::io::BufReader::new(body.into_reader()))?.into_series()? {
        // …
    }
}
```

The reader takes any `BufRead`, holds one series at a time, and bounds what a document may cost
(`xml::Limits`). It refuses `DOCTYPE`, entities beyond the five predefined ones, and data whose
meaning it would have to guess.

## Features

| Feature | Adds |
|---|---|
| (none) | value types only: `TimeRange`, `Resolution`, `Eic`, `Area`, code lists; `no_std`, no allocator |
| `std` | the standard library for the value types |
| `transparency` (default) | `std`, `Query`, `Request` and the reader `xml::read` |
| `schedule` | `std` and `entsoe::schedule`: the ESS 2.3 `ScheduleMessage` a balancing-group manager sends its TSO (without the reader) |
| `client` | `Client`: rate limiter (300/min, shared by clones), retries with backoff and `Retry-After`, paging with `offset`, re-splitting when the platform says a period is too long, clipping and joining. rustls on aws-lc-rs with the OS trust store; HTTPS only; no redirects |
| `serde` | `Serialize`/`Deserialize` for the value types, `Serialize` for series |
| `tracing` | `client` plus its events: request, retry, wait, re-split (never the token) |

Times are `jiff`; for `time` or `chrono`, convert at the edge:
`time::OffsetDateTime::from_unix_timestamp(ts.as_second())`.

## Schedules

With the `schedule` feature, entsoe also writes: the ESS 2.3 `ScheduleMessage` in which a
balancing-group manager nominates internal trades within a German control area to its TSO.

```rust
use entsoe::schedule::{Quantity, ScheduleMessage, TradeSeries};
use entsoe::jiff::{Timestamp, civil::date};
use entsoe::Eic;

let sender: Eic = "11XSUEDWESTSTRO8".parse()?;      // the balancing group
let xml = ScheduleMessage {
    id: "Trade20260329".into(),
    revision: 1,
    sender,
    receiver: "10XDE-EON-NETZ-C".parse()?,         // the TSO
    area: "10YDE-EON------1".parse()?,             // its control area
    day: date(2026, 3, 29),                        // 92 quarter hours: the clocks go forward
    created_at: Timestamp::now(),
    series: vec![TradeSeries {
        id: "Sale".into(),
        revision: 1,
        delivering: sender,
        receiving: "11XENERGIE2----H".parse()?,
        quantities: vec![Quantity::from_kw(3_500_043)?; 92], // written as 3500.043 MW
    }],
}
.to_xml()?;
```

`to_xml` checks every rule of the German profile before it writes a byte: the day's quarter
hours, ids, revisions, the kind and check character of every code, overlapping trades. The
output validates against ENTSO-E's ESS 2.3 DTD and XSD.

## The data's terms

The data are published under ENTSO-E's
[Terms and Conditions of Use](https://eepublicdownloads.entsoe.eu/clean-documents/mc-documents/transparency-platform/ENTSOE_Transparency_Terms_Conditions.pdf).
This crate reads data; it ships and mirrors none. If you show or republish data:

- name the source: `entsoe::ATTRIBUTION` is `"Source: ENTSO-E Transparency Platform"`;
- check the [list of data available for free re-use](https://eepublicdownloads.entsoe.eu/clean-documents/mc-documents/transparency-platform/List_of_Data_available_for_reuse.pdf)
  first. The list served today (2019) does not include day-ahead prices, actual load or actual
  generation; republishing those needs the primary owner's agreement (for prices, the power
  exchanges).

Documents from the platform are not signed. What you read is what the TLS connection delivered.

The test fixtures are platform answers with every value replaced
(`tests/fixtures/guide/NOTICE`).

## Status

Prices, load and generation; any other item through `Query::raw`; ESS 2.3 schedules. Checked
against entsoe-py's parser on the same bytes, validated against ENTSO-E's schemas, fuzzed, and
tested against hostile input.
MSRV 1.86. Documentation: [docs.rs/entsoe](https://docs.rs/entsoe) and
[the site](https://hupe1980.github.io/entsoe/).

## License

MIT or Apache-2.0, at your option.
