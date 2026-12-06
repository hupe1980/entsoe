+++
title = "Status"
description = "What entsoe supports today, the Rust versions it builds on, and how its correctness is checked: real answers, a second reader, schemas, fuzzing."
weight = 80
+++

## Supported

| Area | Support |
|---|---|
| Day-ahead prices, actual load, generation per production type | typed constructors |
| Any other data item | `Query::raw`; Publication and Generation-Load documents are read |
| Acknowledgements ("no data", refusals) | read and classified |
| ESS 2.3 schedules (feature `schedule`) | written: internal trades within a German control area |
| ZIP answers (outages), balancing documents | not read |

Rust 1.86 or newer. The value types build without `std` and without an allocator.

## How correctness is checked

- **Real answers.** The test fixtures are the API guide's 30 Publication and Generation-Load
  example answers with every value replaced by a scrambled one of the same shape. Each validates
  against ENTSO-E's XSDs.
- **A second reader.** entsoe-py 1.0.0 reads the same bytes in a separate process, its
  dependencies locked by hash, and every point is compared. Each known difference is explained in
  `oracle/EXPECTED.md`: a placeholder area code in the guide, and entsoe-py's handling of yearly,
  monthly and weekly resolutions.
- **Time.** Every market day from 1996 to 2100 equals the Europe/Brussels day of the time zone
  database.
- **The client** runs against a local server that plays the platform: retries, bans, redirects,
  paging, the offset ceiling, re-splitting, clipping and joining. The token is asserted absent
  from every URL, error, `Debug` output and log event.
- **Hostile input.** Bounds, strictness and escaping have their own tests; four fuzz targets
  cover the reader, the value types, the acknowledgement classifier and the schedule writer.
- **Memory.** Reading a 25 MB document of 100 series holds one series at a time.
- **Schedules.** The writer's output is valid against ENTSO-E's ESS 2.3 DTD and XSD, and is
  byte-identical to that of the `entsoe-edi` crate it replaces.

Changes between versions are in the
[changelog](https://github.com/hupe1980/entsoe/blob/main/CHANGELOG.md).
