+++
title = "Queries"
description = "Data items, areas and EICs, market days and ranges, how a range is split into requests, and raw queries for any other item."
weight = 20
+++

A `Query` is a data item with its parameters, named the way the platform wants them for that
item. It is a plain value: build it, look at its requests, send them yourself or give it to the
client.

## The data items

| Constructor | Data item | Parameters sent | Longest period |
|---|---|---|---|
| `Query::day_ahead_prices(area, range)` | 12.1.D Day-ahead prices | `documentType=A44`, `in_Domain`, `out_Domain`, `contract_MarketAgreement.type=A01`; for DE_LU and AT also `classificationSequence_AttributeInstanceComponent.position=1` | 1 year |
| `Query::actual_load(area, range)` | 6.1.A Actual total load | `documentType=A65`, `processType=A16`, `outBiddingZone_Domain` | 1 month |
| `Query::generation_per_type(area, range)` | 16.1.B&C Actual generation per production type | `documentType=A75`, `processType=A16`, `in_Domain` | 1 month |
| `Query::raw(document_type, range)` | anything else | `documentType`, plus what you add with `.param` | 1 year, or `.max_period(…)` |

Modifiers:

- `.sequence(n)`: for prices, 1 is the day-ahead coupling, 2 the second auction in DE_LU and AT.
- `.all_sequences()`: every sequence.
- `.psr_type(PsrType::WindOffshore)`: one production type.
- `.param(name, value)`: any parameter; values are percent-encoded where needed.
  `periodStart`, `periodEnd` and `offset` are set per request.
- `.max_period(Resolution::Months(1))`: the longest period for a raw query.

## Areas and EICs

Every domain is an [EIC](https://www.entsoe.eu/data/energy-identification-codes-eic/), a
16-character Energy Identification Code. `Area` names the ones people mean:

```rust
use entsoe::{Area, Eic};

let a = Area::DE_LU;                       // a constant
let b: Area = "NO2".parse()?;              // by short code, case and - or _ ignored
let c: Area = "10YFR-RTE------C".parse()?; // by EIC
let e: Eic = "10YDOM-REGION-1V".parse()?;  // any EIC, named or not
assert_eq!(a.name(), "Germany-Luxembourg");
```

The constants cover the day-ahead coupling's bidding zones, the other European zones (CH, GB,
the Western Balkans, …), a few countries and control areas, and the retired DE_AT_LU
(`valid_until`). Wherever a query takes an area it takes `impl Into<Eic>`, so a code without a
constant works the same.

## Ranges

`TimeRange` is a half-open range `[start, end)` in UTC, on whole minutes.

```rust
use entsoe::TimeRange;
use entsoe::jiff::civil::date;

let day = TimeRange::market_day(date(2026, 3, 29));          // 23 hours: summer time starts
let q1 = TimeRange::market_days(date(2026, 1, 1), date(2026, 3, 31));
let exact = TimeRange::new("2026-01-01T06:00Z".parse()?, "2026-01-01T12:00Z".parse()?)?;
```

Market days follow the EU summer time rule, so no time zone database is needed. For another
zone's local day, build the range with `jiff` and `TimeRange::new`.

## How a range becomes requests

```rust
for request in query.requests() {
    println!("{} covers {}", request.url(), request.range());
}
```

`requests()` cuts the range into pieces of at most the item's longest period, counted from each
piece's start with calendar months in UTC, which is how the platform checks a request. A
consequence: a month in Central European Time does not always fit one `P1M` request. March
starts on 28 February at 23:00 UTC, and one UTC month later is 28 March, so March takes two
requests. November fits one; December takes two.

URLs never contain the token. Send it in the `SECURITY_TOKEN` header (`entsoe::TOKEN_HEADER`).
