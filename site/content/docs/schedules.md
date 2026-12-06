+++
title = "Schedules"
description = "Write the ESS 2.3 ScheduleMessage a balancing-group manager sends its TSO: internal trades within a German control area, checked before any byte is written."
weight = 45
+++

With the feature `schedule`, entsoe writes the ESS 2.3 `ScheduleMessage` in which a
balancing-group manager nominates internal trades within one German control area to its TSO
(business type `A02`, process `A17`). The feature needs neither the reader nor the client.

```toml
[dependencies]
entsoe = { version = "0.1", default-features = false, features = ["schedule"] }
```

```rust
use entsoe::schedule::{Quantity, ScheduleMessage, TradeSeries, delivery_window};
use entsoe::jiff::{Timestamp, civil::date};
use entsoe::{Eic, Resolution};

let day = date(2026, 10, 25); // the clocks go back: 100 quarter hours
let slots = Resolution::PT15M.count(delivery_window(day)?).unwrap_or(0) as usize;

let sender: Eic = "11XSUEDWESTSTRO8".parse()?;
let xml = ScheduleMessage {
    id: "Trade20261025".into(),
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
        quantities: vec![Quantity::from_kw(42)?; slots], // 0.042 MW
    }],
}
.to_xml()?;
```

## The rules it checks

`to_xml` checks the whole schedule before it writes a byte; a refusal is a `ScheduleError`
that names the field, the series or the quarter hour.

| Rule | Error |
|---|---|
| One quantity per quarter hour of the delivery day (92, 96 or 100), zeros included | `IntervalCount` |
| Ids: 1–35 ASCII letters or digits; series ids unique | `InvalidId`, `DuplicateId` |
| Revisions 1–999; a series revision at most the message's | `InvalidRevision` |
| Sender and trade parties are party codes (`..X…`), the receiver a TSO (`10X…`), the area a control area (`10Y…`), each with a valid check character | `WrongCode` |
| Every trade involves the sender and two different parties; each direction once | `InvalidParties`, `DuplicateTrade` |
| A trade and its reverse never both deliver in one quarter hour | `OverlappingFlows` |
| Quantities fit the 17 characters of the field | `QuantityTooLong` |
| The day starts in UTC years 2000–2099, the range checked against the schema | `DayOutsideSchemaRange` |

Quantities are whole kilowatts, written in megawatts with the shortest exact decimal. The
creation time is written in UTC to whole seconds. The same input always gives the same bytes.

The reader reports a wrong EIC check character and accepts the code, because the platform
decides which codes exist; the writer refuses it, because a schedule is your own statement and a
mistyped code is a rejected nomination.

## Your part

Keep the message id across revisions, keep accepted series as they were, and give changed or
added series the new message revision. Sending, signing and acknowledgements (AS4 in Germany)
are your transport's.

## Sources

The output validates against ENTSO-E's ESS 2.3 DTD and XSD. It replaces the `entsoe-edi` crate
and writes the same bytes for the same input. Rules from the German TSOs' *Prozessbeschreibung Fahrplananmeldung in Deutschland* v4.6 (Annex
A.2.1, A.5.1–A.5.4, Table F-1) and ETSO's *Scheduling System Implementation Guide* v2r3.
