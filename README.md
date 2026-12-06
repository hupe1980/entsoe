# entsoe

The ENTSO-E Transparency Platform for Rust.

> Experimental: pre-1.0, the API can change.

The European Network of Transmission System Operators for Electricity publishes the
EU's electricity market data on its Transparency Platform: day-ahead prices, load,
generation per production type, forecasts, cross-border flows, outages and balancing.
The answers are IEC 62325-451-6 market documents. The goal of this crate is a typed query
builder and streaming, bounded parsers for those documents, checked against entsoe-py on
recorded responses.

This first release holds the document types of the first scope and the time resolutions
the platform uses (code list of the ENTSO-E EDI library):

```rust
use entsoe::{DocumentType, Resolution};

assert_eq!(DocumentType::from_code("A44"), Some(DocumentType::PriceDocument));
assert_eq!(Resolution::parse("PT15M").map(|r| r.minutes()), Some(15));
```

The platform's data are published by ENTSO-E under its own terms of use; an API token
is free after registration. Whoever republishes the data follows those terms. This crate
only reads them.

Dual-licensed under MIT or Apache-2.0.
