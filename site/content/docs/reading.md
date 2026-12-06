+++
title = "Reading answers"
description = "The reader: series and their identity, Periods and points, A03 curves, gaps, clipping, acknowledgements, limits, and using your own HTTP stack."
weight = 30
+++

`xml::read` takes any `BufRead` and tells you what the answer is:

```rust
use entsoe::xml::{self, Response};

match xml::read(reader)? {
    Response::Series(series) => {
        println!("document {}", series.document().mrid);
        for s in series {
            let s = s?;
            // …
        }
    }
    Response::NoData(_) => {}
    Response::Refused(ack) => eprintln!("{} ({:?})", ack.text, ack.refusal),
}
```

`Response::into_series()` collects the series, turns "no data" into an empty list and a
refusal into `Error::Refused`.

## Series

A `Series` is one time series as published. Its identity fields tell it apart from the others
in the answer:

| Field | Example |
|---|---|
| `business_type` | `A62` spot price, `A01` production, `A04` consumption |
| `in_domain`, `out_domain` | the area, as an `Eic` |
| `contract_type`, `auction_type` | `A01` day-ahead |
| `sequence` | 1 the coupling, 2 the second auction |
| `psr_type` | `B16` solar, `B19` wind onshore, … |
| `object_aggregation`, `resource`, `unit`, `unit_name` | unit-level data |
| `measure` | `EUR/MWH` or `MAW` |
| `curve_type` | `A01` or `A03` |

`series.flow()` says whether a generation series is generation into the area or consumption out
of it (pumped storage publishes both). `series.resolution()` is the resolution when every Period
has the same.

## Periods and points

A series holds one or more `Period`s, in order, never overlapping. `series.points()` yields
every point:

```rust
for p in series.points() {
    println!("{} → {}: {}", p.start, p.end, p.value);
}
```

- `start` and `end` are `jiff::Timestamp`s in UTC. Fixed resolutions (`PT15M`, `PT60M`, `PT4S`)
  step in seconds; days, weeks, months and years step in the local calendar from the Period's
  local midnight, so a `P1D` step across a summer time change is 23 or 25 hours.
- `value` is a `Decimal` as published: `104.90` stays `104.90`. A point of a capacity
  allocation that publishes a quantity and a price has the price in `price`.
- `A03` curves publish a point only where the value changes; the reader repeats it for the
  positions that follow, within the Period. It never fills across Periods: a gap between Periods
  stays one, and `series.gaps()` names it.

`period.published()` gives the (position, value) pairs as published, before filling.

## Clipping

`series.clip(range)` keeps the points that start in `range`. An `A03` value that began before
the range still applies to the first kept position. The client clips every answer to the piece
it asked for.

## Strict where meaning is at stake

These are errors that name the series, Period and position, never a guess: a position out of
range, going backwards or repeated; an `A01` Period with a position missing; a Period whose end
is not a whole number of resolutions from its start; a curve type other than `A01` and `A03`; a
value that is not a decimal; a generation series with both or neither domain. Unknown elements
are skipped.

One exception the platform needs: a Period shorter than one resolution step has one position.
Installed capacity, for example, publishes a year's value over a one-day interval.

## Limits

`xml::read_with(input, Limits::default().max_document_bytes(16 << 20))`:

| Limit | Default |
|---|---|
| `max_document_bytes` | 64 MiB, counted as bytes are read |
| `max_points` | 10 million per document, counted after filling |
| text per element (fixed) | 4 KiB |
| nesting (fixed) | 8 |
| positions per Period (fixed) | 999 999 |

`DOCTYPE` and entity declarations are refused; the five predefined entities and character
references are read. A ZIP body, an HTML page or plain text is an error that says so.

## With your own HTTP stack

```rust
use entsoe::{xml, Query, TOKEN_HEADER};

for request in query.requests() {
    let mut answer = ureq::get(request.url()).header(TOKEN_HEADER, &token).call()?;
    let series = xml::read(std::io::BufReader::new(answer.body_mut().as_reader()))?.into_series()?;
    // Clip to request.range() if you need exactly the range.
}
```

The repository's `sans_io` example does this, and reads a file when given one.
