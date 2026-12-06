//! Queries: what to ask the platform, as requests without I/O.

use crate::time::write_query_time;
use crate::{Area, BASE_URL, DocumentType, Eic, PsrType, Resolution, TimeRange};
use core::fmt::Write as _;
use std::string::{String, ToString};
use std::vec::Vec;

const SEQUENCE: &str = "classificationSequence_AttributeInstanceComponent.position";

/// The data item a query asks for. Requests of the same item share what the client learns about
/// the platform's longest period.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Item {
    DayAheadPrices,
    ActualLoad,
    GenerationPerType,
    Raw(DocumentType),
}

/// A data item with its parameters, named the way the platform wants them for that item.
///
/// A query is a value: build it, inspect its [`requests`](Self::requests), send them yourself, or
/// give it to [`Client::fetch`](crate::Client::fetch).
///
/// ```
/// use entsoe::{Area, Query, TimeRange};
/// use entsoe::jiff::civil::date;
///
/// let q = Query::day_ahead_prices(Area::DE_LU, TimeRange::market_day(date(2026, 12, 5)));
/// let r = q.requests().next().unwrap();
/// assert_eq!(
///     r.url(),
///     "https://web-api.tp.entsoe.eu/api?documentType=A44&in_Domain=10Y1001A1001A82H\
///      &out_Domain=10Y1001A1001A82H&contract_MarketAgreement.type=A01\
///      &classificationSequence_AttributeInstanceComponent.position=1\
///      &periodStart=202612042300&periodEnd=202612052300"
/// );
/// ```
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Query {
    item: Item,
    range: TimeRange,
    params: Vec<(String, String)>,
    max_period: Resolution,
}

impl Query {
    fn new(item: Item, range: TimeRange, max_period: Resolution) -> Self {
        Query { item, range, params: Vec::new(), max_period }
    }

    fn with(mut self, name: &str, value: impl ToString) -> Self {
        self.set(name, value.to_string());
        self
    }

    fn set(&mut self, name: &str, value: String) {
        match self.params.iter_mut().find(|(k, _)| k == name) {
            Some(p) => p.1 = value,
            None => self.params.push((name.into(), value)),
        }
    }

    /// Day-ahead prices (A44) of a bidding zone: the single day-ahead coupling's prices.
    ///
    /// Asks for `contract_MarketAgreement.type=A01` (day-ahead). For DE_LU and AT, which also
    /// publish a second auction, it asks for sequence 1, the coupling's price;
    /// [`sequence`](Self::sequence) asks for another, [`all_sequences`](Self::all_sequences) for
    /// all. Longest period per request: one year.
    pub fn day_ahead_prices(area: impl Into<Eic>, range: TimeRange) -> Self {
        let eic = area.into();
        let q = Query::new(Item::DayAheadPrices, range, Resolution::Years(1))
            .with("documentType", "A44")
            .with("in_Domain", eic)
            .with("out_Domain", eic)
            .with("contract_MarketAgreement.type", "A01");
        if eic == Area::DE_LU.eic() || eic == Area::AT.eic() { q.with(SEQUENCE, 1) } else { q }
    }

    /// Actual total load (A65, process A16) of a bidding zone, control area or country.
    /// Longest period per request: one month.
    pub fn actual_load(area: impl Into<Eic>, range: TimeRange) -> Self {
        Query::new(Item::ActualLoad, range, Resolution::Months(1))
            .with("documentType", "A65")
            .with("processType", "A16")
            .with("outBiddingZone_Domain", area.into())
    }

    /// Actual generation per production type (A75, process A16), one series per type and
    /// direction. [`psr_type`](Self::psr_type) asks for one type. Longest period per request: one
    /// month.
    pub fn generation_per_type(area: impl Into<Eic>, range: TimeRange) -> Self {
        Query::new(Item::GenerationPerType, range, Resolution::Months(1))
            .with("documentType", "A75")
            .with("processType", "A16")
            .with("in_Domain", area.into())
    }

    /// Any other data item: the document type and the range; add the rest with
    /// [`param`](Self::param). The longest period per request is one year unless
    /// [`max_period`](Self::max_period) says otherwise; the client also learns it from the
    /// platform's refusal.
    ///
    /// ```
    /// use entsoe::{Area, DocumentType, ProcessType, Query, TimeRange};
    /// use entsoe::jiff::civil::date;
    ///
    /// // Day-ahead total load forecast.
    /// let q = Query::raw(DocumentType::SystemTotalLoad, TimeRange::market_day(date(2026, 12, 5)))
    ///     .param("processType", ProcessType::DayAhead)
    ///     .param("outBiddingZone_Domain", Area::FR.eic());
    /// assert!(q.requests().next().unwrap().url().contains("processType=A01"));
    /// ```
    pub fn raw(document_type: DocumentType, range: TimeRange) -> Self {
        Query::new(Item::Raw(document_type), range, Resolution::Years(1)).with("documentType", document_type)
    }

    /// Ask for the series of this classification sequence only (for prices: 1 is the day-ahead
    /// coupling, 2 the second auction in DE_LU and AT).
    pub fn sequence(self, n: u32) -> Self {
        self.with(SEQUENCE, n)
    }

    /// Ask for every classification sequence.
    pub fn all_sequences(mut self) -> Self {
        self.params.retain(|(k, _)| k != SEQUENCE);
        self
    }

    /// Ask for one production type.
    pub fn psr_type(self, psr_type: PsrType) -> Self {
        self.with("psrType", psr_type)
    }

    /// Set a parameter, replacing one of the same name. Characters other than letters, digits,
    /// `.`, `_` and `-` are percent-encoded. `periodStart`, `periodEnd` and `offset` are set per
    /// request and cannot be set here.
    pub fn param(mut self, name: &str, value: impl core::fmt::Display) -> Self {
        if !matches!(name, "periodStart" | "periodEnd" | "offset" | "securityToken") {
            self.set(name, value.to_string());
        }
        self
    }

    /// The longest period the platform accepts per request for this item.
    pub fn max_period(mut self, max: Resolution) -> Self {
        self.max_period = max;
        self
    }

    /// The range asked for.
    pub fn range(&self) -> TimeRange {
        self.range
    }

    /// The parameters, without `periodStart`, `periodEnd` and `offset`.
    pub fn params(&self) -> impl Iterator<Item = (&str, &str)> {
        self.params.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    /// One request per piece of the range, each at most the item's longest period, counted from
    /// the start in UTC with calendar months, as the platform counts.
    pub fn requests(&self) -> impl Iterator<Item = Request> + '_ {
        self.requests_split(self.max_period)
    }

    pub(crate) fn requests_split(&self, max: Resolution) -> impl Iterator<Item = Request> + '_ {
        self.range.split(max).map(move |piece| self.request(piece))
    }

    #[cfg(feature = "client")]
    pub(crate) fn request_max_period(&self) -> Resolution {
        self.max_period
    }

    #[cfg(feature = "client")]
    pub(crate) fn item(&self) -> Item {
        self.item
    }

    pub(crate) fn request(&self, range: TimeRange) -> Request {
        let mut url = String::from(BASE_URL);
        let query_start = url.len();
        let mut sep = '?';
        for (k, v) in &self.params {
            url.push(sep);
            encode(&mut url, k);
            url.push('=');
            encode(&mut url, v);
            sep = '&';
        }
        url.push_str(if sep == '?' { "?periodStart=" } else { "&periodStart=" });
        let _ = write_query_time(&mut url, range.start());
        url.push_str("&periodEnd=");
        let _ = write_query_time(&mut url, range.end());
        Request { url, query_start, range }
    }
}

fn encode(out: &mut String, s: &str) {
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-') {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
}

/// One HTTP GET: the URL without the token, and the piece of the range it covers.
///
/// Send it with the token in the [`TOKEN_HEADER`](crate::TOKEN_HEADER) header.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Request {
    url: String,
    query_start: usize,
    range: TimeRange,
}

impl Request {
    /// The full URL on [`BASE_URL`](crate::BASE_URL). Contains no token.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The query string, from `?` on, to append to another base URL.
    pub fn query(&self) -> &str {
        self.url.get(self.query_start..).unwrap_or("")
    }

    /// The piece of the query's range this request covers.
    pub fn range(&self) -> TimeRange {
        self.range
    }

    /// The same request for the page starting at series `offset` (the platform sends at most 100
    /// series per answer).
    pub fn with_offset(&self, offset: u32) -> Request {
        let mut r = self.clone();
        if let Some(i) = r.url.find("&offset=") {
            r.url.truncate(i);
        }
        let _ = write!(r.url, "&offset={offset}");
        r
    }
}
