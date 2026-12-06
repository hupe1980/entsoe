//! European electricity market data for Rust: day-ahead prices, load and generation from the
//! ENTSO-E Transparency Platform as exact, interval-correct series; and the ESS 2.3 schedules
//! balancing groups send their TSO (module `schedule`, feature `schedule`).
//!
//! ```no_run
//! # #[cfg(feature = "client")]
//! # async fn run() -> Result<(), entsoe::Error> {
//! use entsoe::{Area, Client, Query, TimeRange};
//! use entsoe::jiff::civil::date;
//!
//! let client = Client::from_env()?; // ENTSOE_TOKEN
//! let day = TimeRange::market_day(date(2026, 12, 5));
//! for series in client.fetch(&Query::day_ahead_prices(Area::DE_LU, day)).await? {
//!     for point in series.points() {
//!         println!("{} {}", point.start, point.value); // 2026-12-04T23:00:00Z 104.90
//!     }
//! }
//! # Ok(()) }
//! ```
//!
//! # Layers
//!
//! | Layer | Feature | What |
//! |---|---|---|
//! | values | none (`no_std`, no allocation) | [`TimeRange`], [`Resolution`], [`Eic`], [`Area`], the code lists such as [`PsrType`] |
//! | queries | `transparency` (default) | [`Query`] builds the platform's requests, split by each item's longest period; no I/O |
//! | reader | `transparency` (default) | [`xml::read`] turns an answer's bytes into [`xml::Series`], streaming and bounded |
//! | client | `client` | [`Client::fetch`]: the token in a header, a rate limiter, retries, paging, re-splitting, clipping and joining |
//! | schedules | `schedule` | `schedule::ScheduleMessage`: the ESS 2.3 schedule a balancing-group manager sends its TSO; written, every rule checked first |
//!
//! With your own HTTP stack, use the first three: build the requests, send them with the token
//! in the [`TOKEN_HEADER`] header, and read the answers.
//!
//! # What you get
//!
//! - Every series the platform published, with its identity (business type, domains, contract
//!   type, sequence, production type, …). Nothing is merged, resampled or filled; a gap between
//!   two Periods stays a gap.
//! - Values as [`Decimal`], exactly as published (`104.90` stays `104.90`).
//! - Times as [`jiff::Timestamp`]s in UTC; each point has its start and end.
//!
//! # The data's terms
//!
//! The data come from the ENTSO-E Transparency Platform under its terms of use; show
//! [`ATTRIBUTION`] where you show them. This crate is not affiliated with or endorsed by ENTSO-E.
//!
//! Documents from the platform are not signed: what you read is what the TLS connection
//! delivered. Treat the values as published data, not as evidence.
#![no_std]
#![forbid(unsafe_code)]
#![cfg_attr(docsrs, feature(doc_cfg))]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing))]

#[cfg(feature = "std")]
extern crate std;

pub use jiff;
pub use rust_decimal::Decimal;

pub mod area;
pub mod code;
mod error;
mod time;

#[cfg(feature = "client")]
#[cfg_attr(docsrs, doc(cfg(feature = "client")))]
mod client;
#[cfg(feature = "transparency")]
mod query;
#[cfg(feature = "schedule")]
#[cfg_attr(docsrs, doc(cfg(feature = "schedule")))]
pub mod schedule;
#[cfg(feature = "transparency")]
#[cfg_attr(docsrs, doc(cfg(feature = "transparency")))]
pub mod xml;

pub use area::{Area, Eic};
pub use code::{
    AuctionType, BusinessType, Code, ContractType, Currency, CurveType, DocumentType, ObjectAggregation,
    ProcessType, PsrType, UnitOfMeasure,
};
pub use error::ParseError;
pub use time::{Resolution, TimeRange};

#[cfg(feature = "client")]
pub use client::{Client, ClientBuilder, Token};
#[cfg(feature = "transparency")]
pub use error::Error;
#[cfg(feature = "transparency")]
pub use query::{Query, Request};

/// The source line the platform's terms of use ask for wherever the data are shown.
pub const ATTRIBUTION: &str = "Source: ENTSO-E Transparency Platform";

/// The HTTP header that carries the token. Send the token there, never in the URL.
pub const TOKEN_HEADER: &str = "SECURITY_TOKEN";

/// The platform's API endpoint.
pub const BASE_URL: &str = "https://web-api.tp.entsoe.eu/api";
