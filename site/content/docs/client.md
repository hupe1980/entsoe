+++
title = "The client"
description = "What Client::fetch does: splitting, rate limiting, retries, paging, re-splitting, clipping and joining; settings, TLS, and tracing."
weight = 40
+++

The `client` feature adds `Client`, with one method:

```rust
let series: Vec<Series> = client.fetch(&query).await?;
```

## What `fetch` does

1. **Split** the range into pieces of the item's longest period (see
   [Queries](@/docs/queries.md#how-a-range-becomes-requests)).
2. **Send** each piece's request with the token in the `SECURITY_TOKEN` header, one after
   another, through a rate limiter: 300 requests a minute by default, spaced evenly and shared
   by every clone of the client.
3. **Retry** HTTP 429, 502, 503, 504, 527, 599 and connection failures with exponential backoff
   and full jitter (up to 60 s), or after the server's `Retry-After`. A ban whose end the platform
   names is not retried: it is `Refusal::RateLimited { until }`.
4. **Read** the answer. "No data" is nothing. A "period too long" refusal makes the client split
   the piece by the period the platform names, remember it for the item, and go on. Any other
   refusal is `Error::Refused`.
5. **Page.** The platform sends at most 100 series per answer; a full page is followed with
   `offset=100, 200, …` up to `max_offset` (4 800 by default). Reaching it with more to come is
   `Error::OffsetCeiling`, never a silent end.
6. **Clip** each series to its piece, so the result covers exactly your range.
7. **Join** a series whose identity occurs exactly once in each of two consecutive pieces into
   one series with the Periods of both. Ambiguous identities stay separate.

## Settings

```rust
use std::time::Duration;
use entsoe::Client;

let client = Client::builder()
    .token(std::env::var("ENTSOE_TOKEN")?)
    .rate_limit_per_minute(120)     // default 300
    .max_retries(5)                 // default 3
    .max_offset(9_900)              // default 4 800
    .timeout(Duration::from_secs(60)) // default 120 s
    .build()?;
```

`Client::new(token)` and `Client::from_env()` use the defaults. A client is cheap to clone; its
clones share the limiter, so share one client per process.

## Transport

- HTTPS only. An `http://` base URL needs `.allow_insecure_base_url(true)`, which exists for
  tests against a local server.
- Redirects are not followed.
- rustls on aws-lc-rs, with the operating system's trust store; HTTP/2.
- Connect timeout 10 s; request timeout 120 s.
- The body is read up to `max_document_bytes`; a larger `Content-Length` fails before reading.

## Tracing

With the `tracing` feature, the client emits `debug` events for each request (URL without the
token, attempt) and response (status, bytes), and `warn` events for retries, waits and
re-splits, under the target `entsoe`.
