//! The async client.

mod limiter;

use crate::error::escape_quoted;
use crate::query::Item;
use crate::xml::{self, Limits, Refusal, Response, Series};
use crate::{Error, Query, Request, Resolution, TOKEN_HEADER, TimeRange};
use limiter::Limiter;
use reqwest::header::{HeaderValue, RETRY_AFTER};
use std::boxed::Box;
use std::collections::{HashMap, VecDeque};
use std::string::{String, ToString};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use std::vec::Vec;

/// The platform sends at most this many series per answer and pages the rest with `offset`.
const PAGE: usize = 100;

macro_rules! event {
    ($level:ident, $($arg:tt)*) => {
        #[cfg(feature = "tracing")]
        tracing::$level!(target: "entsoe", $($arg)*);
    };
}

/// The platform's security token. `Debug` prints `Token(***)`; there is no `Display`.
#[derive(Clone, PartialEq, Eq)]
pub struct Token(Box<str>);

impl Token {
    /// A token.
    pub fn new(token: impl Into<String>) -> Self {
        Token(token.into().trim().into())
    }
}

impl core::fmt::Debug for Token {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Token(***)")
    }
}

impl<T: Into<String>> From<T> for Token {
    fn from(t: T) -> Self {
        Token::new(t)
    }
}

/// The client: one method, [`fetch`](Self::fetch). Cheap to clone; clones share the rate limiter.
///
/// ```no_run
/// # async fn run() -> Result<(), entsoe::Error> {
/// use entsoe::{Area, Client, Query, TimeRange};
/// use entsoe::jiff::civil::date;
///
/// let client = Client::from_env()?;
/// let january = TimeRange::market_days(date(2026, 1, 1), date(2026, 1, 31));
/// let load = client.fetch(&Query::actual_load(Area::FR, january)).await?;
/// # Ok(()) }
/// ```
#[derive(Clone, Debug)]
pub struct Client {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    http: reqwest::Client,
    token: HeaderValue,
    base_url: String,
    limiter: Limiter,
    max_retries: u32,
    max_offset: u32,
    limits: Limits,
    /// The longest period the platform named per item, smaller than the query's.
    learned: Mutex<HashMap<Item, Resolution>>,
}

/// Settings for a [`Client`].
#[derive(Clone, Debug)]
pub struct ClientBuilder {
    token: Option<Token>,
    base_url: String,
    rate_limit_per_minute: u32,
    max_retries: u32,
    max_offset: u32,
    timeout: Duration,
    limits: Limits,
    allow_insecure_base_url: bool,
}

impl Default for ClientBuilder {
    fn default() -> Self {
        ClientBuilder {
            token: None,
            base_url: crate::BASE_URL.into(),
            rate_limit_per_minute: 300,
            max_retries: 3,
            max_offset: 4_800,
            timeout: Duration::from_secs(120),
            limits: Limits::default(),
            allow_insecure_base_url: false,
        }
    }
}

impl ClientBuilder {
    /// The token (required).
    pub fn token(mut self, token: impl Into<Token>) -> Self {
        self.token = Some(token.into());
        self
    }

    /// Another endpoint, such as a proxy. HTTPS only, unless
    /// [`allow_insecure_base_url`](Self::allow_insecure_base_url).
    pub fn base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = url.into();
        self
    }

    /// Requests per minute, spaced evenly, shared by the client's clones. Default 300; the
    /// platform is reported to ban for ten minutes beyond 400.
    pub fn rate_limit_per_minute(mut self, n: u32) -> Self {
        self.rate_limit_per_minute = n.max(1);
        self
    }

    /// Retries per request after HTTP 429, 502, 503, 504, 527, 599 or a connection error.
    /// Default 3.
    pub fn max_retries(mut self, n: u32) -> Self {
        self.max_retries = n;
        self
    }

    /// The highest `offset` the client pages to; reaching it with more to come is
    /// [`Error::OffsetCeiling`]. Default 4 800.
    pub fn max_offset(mut self, n: u32) -> Self {
        self.max_offset = n;
        self
    }

    /// The timeout of one request. Default 120 s.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// The reader's limits.
    pub fn limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    /// Allow an `http://` base URL, for tests against a local server. Never for the platform.
    pub fn allow_insecure_base_url(mut self, allow: bool) -> Self {
        self.allow_insecure_base_url = allow;
        self
    }

    /// The client.
    pub fn build(self) -> Result<Client, Error> {
        let token = self.token.ok_or(Error::Config("no token: set ENTSOE_TOKEN or call .token()"))?;
        if token.0.is_empty() {
            return Err(Error::Config("the token is empty"));
        }
        let mut header = HeaderValue::from_str(&token.0)
            .map_err(|_| Error::Config("the token contains characters a header cannot carry"))?;
        header.set_sensitive(true);
        let https = self.base_url.starts_with("https://");
        if !https && !(self.allow_insecure_base_url && self.base_url.starts_with("http://")) {
            return Err(Error::Config("the base URL must start with https://"));
        }
        if self.base_url.contains('?') || self.base_url.contains('#') {
            return Err(Error::Config("the base URL must not have a query or fragment"));
        }
        let http = reqwest::Client::builder()
            .https_only(!self.allow_insecure_base_url)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(10))
            .timeout(self.timeout)
            .user_agent(concat!(
                "entsoe-rs/",
                env!("CARGO_PKG_VERSION"),
                " (+https://github.com/hupe1980/entsoe)"
            ))
            .build()
            .map_err(|e| Error::Http(e.without_url().to_string()))?;
        Ok(Client {
            inner: Arc::new(Inner {
                http,
                token: header,
                base_url: self.base_url.trim_end_matches('/').into(),
                limiter: Limiter::new(self.rate_limit_per_minute),
                max_retries: self.max_retries,
                max_offset: self.max_offset,
                limits: self.limits,
                learned: Mutex::new(HashMap::new()),
            }),
        })
    }
}

impl Client {
    /// A client with this token and the defaults.
    pub fn new(token: impl Into<Token>) -> Result<Self, Error> {
        Client::builder().token(token).build()
    }

    /// A client with the token in the environment variable `ENTSOE_TOKEN`.
    pub fn from_env() -> Result<Self, Error> {
        let token = std::env::var("ENTSOE_TOKEN").map_err(|_| Error::Config("ENTSOE_TOKEN is not set"))?;
        Client::new(token)
    }

    /// The settings.
    pub fn builder() -> ClientBuilder {
        ClientBuilder::default()
    }

    /// Every series of the query's range, as published.
    ///
    /// One request per piece of the item's longest period, sent one after another through the
    /// rate limiter, retried with backoff, paged with `offset`. A piece the platform calls too
    /// long is split by the longest period it names, which the client remembers for the item.
    /// Each series is clipped to its piece, so the result covers exactly the range asked for;
    /// a series that continues across pieces is joined into one.
    ///
    /// "No data" is an empty list. Any other refusal is [`Error::Refused`].
    pub async fn fetch(&self, query: &Query) -> Result<Vec<Series>, Error> {
        let max = self.max_period(query);
        let mut pieces: VecDeque<TimeRange> = query.range().split(max).collect();
        let mut results: Vec<Vec<Series>> = Vec::new();
        while let Some(range) = pieces.pop_front() {
            match self.fetch_piece(query, range).await {
                Ok(series) => results.push(series),
                Err(Error::Refused(ack)) => {
                    let Refusal::PeriodTooLong { max: Some(max) } = ack.refusal else {
                        return Err(Error::Refused(ack));
                    };
                    let smaller: Vec<TimeRange> = range.split(max).collect();
                    if smaller.len() < 2 {
                        return Err(Error::Refused(ack));
                    }
                    event!(warn, item = ?query.item(), max = %max, "period too long; splitting");
                    self.inner
                        .learned
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .insert(query.item(), max);
                    for piece in smaller.into_iter().rev() {
                        pieces.push_front(piece);
                    }
                }
                Err(e) => return Err(e),
            }
        }
        Ok(join(results))
    }

    fn max_period(&self, query: &Query) -> Resolution {
        let learned = self.inner.learned.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        learned.get(&query.item()).copied().unwrap_or_else(|| query.request_max_period())
    }

    /// One piece, every page, clipped.
    async fn fetch_piece(&self, query: &Query, range: TimeRange) -> Result<Vec<Series>, Error> {
        let request = query.request(range);
        let mut all = Vec::new();
        let mut offset: u32 = 0;
        loop {
            let page = if offset == 0 { request.clone() } else { request.with_offset(offset) };
            let series = self.get(&page).await?;
            let full = series.len() >= PAGE;
            all.extend(series.into_iter().filter_map(|s| s.clip(range)));
            if !full {
                return Ok(all);
            }
            offset = offset.saturating_add(PAGE as u32);
            if offset > self.inner.max_offset {
                return Err(Error::OffsetCeiling(self.inner.max_offset));
            }
        }
    }

    /// One request, retried.
    async fn get(&self, request: &Request) -> Result<Vec<Series>, Error> {
        let inner = &self.inner;
        let url = std::format!("{}{}", inner.base_url, request.query());
        let mut attempt = 0;
        loop {
            inner.limiter.acquire().await;
            event!(debug, url = %url, attempt, "request");
            let sent = inner.http.get(&url).header(TOKEN_HEADER, inner.token.clone()).send().await;
            let response = match sent {
                Ok(r) => r,
                Err(e)
                    if attempt < inner.max_retries
                        && (e.is_connect() || e.is_timeout() || e.is_request()) =>
                {
                    let wait = limiter::backoff(attempt);
                    event!(warn, error = %e.without_url(), ?wait, "request failed; retrying");
                    tokio::time::sleep(wait).await;
                    attempt = attempt.saturating_add(1);
                    continue;
                }
                Err(e) => return Err(Error::Http(e.without_url().to_string())),
            };
            let status = response.status().as_u16();
            let retry_after = response
                .headers()
                .get(RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(limiter::retry_after);
            let body = read_body(response, inner.limits.max_document_bytes).await?;
            event!(debug, status, bytes = body.len(), "response");
            let parsed = xml::read_inner(body.as_slice(), inner.limits, Some(status));
            let retryable = matches!(status, 429 | 502 | 503 | 504 | 527 | 599);
            // A ban with a named end is not retried: waiting it out is the caller's decision.
            let banned = matches!(&parsed, Ok(Response::Refused(a)) if matches!(a.refusal, Refusal::RateLimited { until: Some(_) }));
            if retryable && !banned && attempt < inner.max_retries {
                let wait = retry_after.unwrap_or_else(|| limiter::backoff(attempt));
                event!(warn, status, ?wait, "retrying");
                let now = tokio::time::Instant::now();
                inner.limiter.hold_until(now.checked_add(wait).unwrap_or(now));
                attempt = attempt.saturating_add(1);
                continue;
            }
            return match parsed {
                Ok(Response::Series(reader)) if (200..300).contains(&status) => reader.collect(),
                Ok(Response::Series(_)) => {
                    Err(Error::Status { status, head: escape_quoted(body.get(..200).unwrap_or(&body)) })
                }
                Ok(Response::NoData(_)) => Ok(Vec::new()),
                Ok(Response::Refused(ack)) => Err(Error::Refused(ack)),
                Err(Error::NotXml { .. } | Error::UnknownRoot(_)) if !(200..300).contains(&status) => {
                    Err(Error::Status { status, head: escape_quoted(body.get(..200).unwrap_or(&body)) })
                }
                Err(e) => Err(e),
            };
        }
    }
}

/// The body, at most `max` bytes: a larger `Content-Length` or stream is an error.
async fn read_body(mut response: reqwest::Response, max: u64) -> Result<Vec<u8>, Error> {
    if response.content_length().is_some_and(|n| n > max) {
        return Err(Error::Limit { limit: "max_document_bytes", series: None });
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| Error::Http(e.without_url().to_string()))? {
        if (body.len() as u64).saturating_add(chunk.len() as u64) > max {
            return Err(Error::Limit { limit: "max_document_bytes", series: None });
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// Join the series of consecutive pieces: a series whose identity occurs exactly once in each of
/// two consecutive pieces continues; everything else stays separate.
fn join(pieces: Vec<Vec<Series>>) -> Vec<Series> {
    let mut out: Vec<Series> = Vec::new();
    let mut previous: HashMap<crate::xml::Key, usize> = HashMap::new();
    for piece in pieces {
        let mut counts: HashMap<crate::xml::Key, usize> = HashMap::new();
        for s in &piece {
            let n = counts.entry(s.key()).or_default();
            *n = n.saturating_add(1);
        }
        let mut current = HashMap::new();
        for s in piece {
            let key = s.key();
            let unique = counts.get(&key) == Some(&1);
            let index = match previous.get(&key) {
                Some(&i) if unique => {
                    if let Some(target) = out.get_mut(i) {
                        target.append(s);
                    }
                    i
                }
                _ => {
                    out.push(s);
                    out.len().saturating_sub(1)
                }
            };
            if unique {
                current.insert(key, index);
            }
        }
        previous = current;
    }
    out
}
