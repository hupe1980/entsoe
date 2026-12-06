# Changelog

## 0.1.0 (2026-12-07)

A hard cut from 0.0.1: nothing of its API remains.

- Value types (`no_std`, no allocator): `TimeRange` with `market_day` and `market_days` (CET/CEST
  without a time zone database), `Resolution` (any one-unit ISO 8601 duration, `PT4S` to `P1Y`,
  calendar steps from local midnights), `Eic`, `Area` with constants for the European bidding
  zones, and ten code lists generated from ENTSO-E code list 96, each with `Other(Code)`.
- `Query` for day-ahead prices (the day-ahead coupling by default), actual load, generation per
  production type, and any other item through `Query::raw`; `requests()` splits a range by each
  item's longest period as the platform counts it. URLs never carry the token.
- `xml::read`: a streaming, bounded reader for `Publication_MarketDocument`,
  `GL_MarketDocument` and acknowledgements. Series with their identity, Periods, points with
  start, end and exact `Decimal` value, `A03` filling, clipping, gaps; strict checks that name
  the series, Period and position.
- `Client` (feature `client`): token in the `SECURITY_TOKEN` header, a shared rate limiter,
  retries with backoff and `Retry-After`, no retry into a ban, paging with `offset` up to a
  ceiling, re-splitting on "period too long" (remembered per item), clipping and joining.
  rustls on aws-lc-rs; HTTPS only; no redirects.
- Features: `transparency` (default: queries and the reader), `schedule`, `client`, `std`
  (the value types with the standard library), `serde`, and `tracing` (client events; implies
  `client`). Without any feature the crate is the value types alone, `no_std` and without
  allocation.
- `entsoe::schedule` (feature `schedule`, without the reader): the ESS 2.3 `ScheduleMessage` of
  internal trades within a German control area, replacing the `entsoe-edi` crate with the same
  output; every profile rule is checked before writing, and EIC check characters are enforced.
- Fixtures: the API guide's 30 Publication and Generation-Load example answers, values
  scrambled. Checked against entsoe-py 1.0.0 on the same bytes (`just oracle`).
- Maintainers: `just record` records fixtures from the live platform with the crate's own
  requests (token on `curl`'s standard input, five seconds apart) and scrambles them into
  `tests/fixtures/recorded/`.

## 0.0.1 (2026-12-06)

- `DocumentType` (A44, A65, A75) and `Resolution` (PT15M, PT30M, PT60M).
