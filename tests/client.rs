//! The client against a local HTTP server that replays scripted answers and records requests.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

use entsoe::jiff::civil::date;
use entsoe::jiff::{Timestamp, ToSpan};
use entsoe::xml::Refusal;
use entsoe::{Area, Client, DocumentType, Error, Query, Resolution, TimeRange};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const TOKEN: &str = "TOKEN-MARKER-7f3a9c";

struct Answer {
    status: u16,
    headers: Vec<(&'static str, String)>,
    body: String,
}

fn ok(body: String) -> Answer {
    Answer { status: 200, headers: vec![], body }
}

#[derive(Debug, Clone)]
struct Seen {
    target: String,
    head: String,
}

struct Server {
    base: String,
    seen: Arc<Mutex<Vec<Seen>>>,
}

async fn serve(answers: Vec<Answer>) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/api", listener.local_addr().unwrap());
    let answers = Arc::new(Mutex::new(VecDeque::from(answers)));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else { return };
            let answers = answers.clone();
            let log = log.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    let n = socket.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                }
                let head = String::from_utf8_lossy(&buf).into_owned();
                let target = head.split_whitespace().nth(1).unwrap_or_default().to_string();
                log.lock().unwrap().push(Seen { target, head });
                let a = answers.lock().unwrap().pop_front().unwrap_or_else(|| Answer {
                    status: 500,
                    headers: vec![],
                    body: "script exhausted".into(),
                });
                let mut out = format!(
                    "HTTP/1.1 {} X\r\ncontent-length: {}\r\nconnection: close\r\n",
                    a.status,
                    a.body.len()
                );
                for (k, v) in a.headers {
                    out.push_str(&format!("{k}: {v}\r\n"));
                }
                out.push_str("\r\n");
                out.push_str(&a.body);
                let _ = socket.write_all(out.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    Server { base, seen }
}

impl Server {
    fn client(&self) -> entsoe::ClientBuilder {
        Client::builder()
            .token(TOKEN)
            .base_url(&self.base)
            .allow_insecure_base_url(true)
            .rate_limit_per_minute(60_000)
            .max_retries(3)
    }

    fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
}

fn wire(t: Timestamp) -> String {
    t.strftime("%Y-%m-%dT%H:%MZ").to_string()
}

/// A load document with `series` series (sequences 1..) of hourly points over `range`.
fn load(range: TimeRange, series: usize) -> String {
    let hours = Resolution::PT60M.count(range).unwrap();
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
         <GL_MarketDocument xmlns=\"urn:iec62325.351:tc57wg16:451-6:generationloaddocument:3:0\">\
         <mRID>m</mRID><type>A65</type><process.processType>A16</process.processType>",
    );
    for i in 0..series {
        s.push_str(&format!(
            "<TimeSeries><mRID>{}</mRID><businessType>A04</businessType><objectAggregation>A01</objectAggregation>\
             <outBiddingZone_Domain.mRID codingScheme=\"A01\">10YFR-RTE------C</outBiddingZone_Domain.mRID>\
             <quantity_Measure_Unit.name>MAW</quantity_Measure_Unit.name><curveType>A01</curveType>\
             <Period><timeInterval><start>{}</start><end>{}</end></timeInterval><resolution>PT60M</resolution>",
            i + 1,
            wire(range.start()),
            wire(range.end())
        ));
        for p in 1..=hours {
            s.push_str(&format!(
                "<Point><position>{p}</position><quantity>{}</quantity></Point>",
                i * 1000 + p as usize
            ));
        }
        s.push_str("</Period></TimeSeries>");
    }
    s.push_str("</GL_MarketDocument>");
    s
}

/// Several distinct series: different business types make different identities.
fn load_distinct(range: TimeRange, n: usize) -> String {
    let mut doc = load(range, n);
    for i in 0..n {
        doc = doc.replacen(
            "<businessType>A04</businessType>",
            &format!("<businessType>X{:03}</businessType>", i),
            1,
        );
    }
    doc
}

fn ack(text: &str) -> String {
    format!(
        "<Acknowledgement_MarketDocument xmlns=\"urn:iec62325.351:tc57wg16:451-1:acknowledgementdocument:7:0\">\
         <mRID>9cf7daaa-66be-4</mRID><createdDateTime>2026-12-06T10:00:00Z</createdDateTime>\
         <Reason><code>999</code><text>{text}</text></Reason></Acknowledgement_MarketDocument>"
    )
}

fn day() -> TimeRange {
    TimeRange::market_day(date(2026, 1, 15))
}

#[tokio::test]
async fn the_token_travels_only_in_the_header() {
    let server = serve(vec![ok(load(day(), 1))]).await;
    let client = server.client().build().unwrap();
    let series = client.fetch(&Query::actual_load(Area::FR, day())).await.unwrap();
    assert_eq!(series.len(), 1);
    let seen = server.seen();
    assert_eq!(seen.len(), 1);
    assert!(!seen[0].target.contains(TOKEN));
    assert!(
        seen[0]
            .head
            .to_ascii_lowercase()
            .contains(&format!("security_token: {}", TOKEN.to_ascii_lowercase()))
    );
    assert!(!format!("{client:?}").contains(TOKEN));
    assert!(!format!("{:?}", entsoe::Token::new(TOKEN)).contains(TOKEN));
}

#[tokio::test]
async fn errors_do_not_carry_the_token() {
    let server = serve(vec![Answer {
        status: 401,
        headers: vec![],
        body: ack("Unauthorized. Missing or invalid security token."),
    }])
    .await;
    let err = server.client().build().unwrap().fetch(&Query::actual_load(Area::FR, day())).await.unwrap_err();
    assert_eq!(err.refusal(), Some(&Refusal::Unauthorized));
    assert!(!err.to_string().contains(TOKEN) && !format!("{err:?}").contains(TOKEN));
    // A connection failure is reported without the URL.
    let client = Client::builder()
        .token(TOKEN)
        .base_url("http://127.0.0.1:9/api")
        .allow_insecure_base_url(true)
        .max_retries(0)
        .build()
        .unwrap();
    let err = client.fetch(&Query::actual_load(Area::FR, day())).await.unwrap_err();
    assert!(matches!(err, Error::Http(_)), "{err:?}");
    assert!(!err.to_string().contains("127.0.0.1") && !err.to_string().contains(TOKEN), "{err}");
}

#[tokio::test]
async fn redirects_are_not_followed_and_http_needs_an_opt_in() {
    let server = serve(vec![Answer {
        status: 302,
        headers: vec![("location", "http://example.invalid/steal".into())],
        body: String::new(),
    }])
    .await;
    let err = server.client().build().unwrap().fetch(&Query::actual_load(Area::FR, day())).await.unwrap_err();
    assert!(matches!(err, Error::Status { status: 302, .. }), "{err:?}");
    assert_eq!(server.seen().len(), 1);
    let refused = Client::builder().token(TOKEN).base_url("http://127.0.0.1/api").build().unwrap_err();
    assert!(matches!(refused, Error::Config(_)));
    assert!(matches!(Client::builder().build(), Err(Error::Config(_))));
    assert!(matches!(Client::new(""), Err(Error::Config(_))));
    assert!(matches!(Client::new("bad\ntoken"), Err(Error::Config(_))));
}

#[tokio::test]
async fn transient_statuses_are_retried() {
    let retry = |status| Answer { status, headers: vec![("retry-after", "0".into())], body: "busy".into() };
    let server = serve(vec![retry(429), retry(503), retry(527), ok(load(day(), 1))]).await;
    let series = server.client().build().unwrap().fetch(&Query::actual_load(Area::FR, day())).await.unwrap();
    assert_eq!(series.len(), 1);
    assert_eq!(server.seen().len(), 4);

    let server = serve(vec![retry(599), retry(599), retry(599), retry(599)]).await;
    let err = server.client().build().unwrap().fetch(&Query::actual_load(Area::FR, day())).await.unwrap_err();
    assert!(matches!(err, Error::Status { status: 599, .. }), "{err:?}");
    assert_eq!(server.seen().len(), 4, "one try and three retries");
}

#[tokio::test]
async fn a_ban_is_not_retried() {
    let server = serve(vec![Answer {
        status: 429,
        headers: vec![("retry-after", "0".into())],
        body: ack("Requester banned until 2026-12-06T10:10:00Z"),
    }])
    .await;
    let err = server.client().build().unwrap().fetch(&Query::actual_load(Area::FR, day())).await.unwrap_err();
    assert!(matches!(err.refusal(), Some(Refusal::RateLimited { until: Some(_) })), "{err:?}");
    assert_eq!(server.seen().len(), 1);
}

#[tokio::test]
async fn no_data_is_empty() {
    let server = serve(vec![ok(ack("No matching data found for Data item ACTUAL_TOTAL_LOAD"))]).await;
    let series = server.client().build().unwrap().fetch(&Query::actual_load(Area::FR, day())).await.unwrap();
    assert!(series.is_empty());
}

#[tokio::test]
async fn full_pages_are_followed_with_offset() {
    let server = serve(vec![ok(load_distinct(day(), 100)), ok(load_distinct(day(), 1))]).await;
    let series = server.client().build().unwrap().fetch(&Query::actual_load(Area::FR, day())).await.unwrap();
    assert_eq!(series.len(), 101);
    let seen = server.seen();
    assert_eq!(seen.len(), 2);
    assert!(!seen[0].target.contains("offset"));
    assert!(seen[1].target.ends_with("&offset=100"));
}

#[tokio::test]
async fn the_offset_ceiling_is_an_error() {
    let server = serve(vec![ok(load_distinct(day(), 100)), ok(load_distinct(day(), 100))]).await;
    let err =
        server.client().max_offset(100).build().unwrap().fetch(&Query::actual_load(Area::FR, day())).await;
    assert!(matches!(err, Err(Error::OffsetCeiling(100))), "{err:?}");
}

#[tokio::test]
async fn whole_days_are_clipped_to_the_range() {
    let server = serve(vec![ok(load(day(), 1))]).await;
    let start = day().start() + 6.hours();
    let range = TimeRange::new(start, start + 6.hours()).unwrap();
    let series = server.client().build().unwrap().fetch(&Query::actual_load(Area::FR, range)).await.unwrap();
    let points: Vec<_> = series[0].points().collect();
    assert_eq!(points.len(), 6);
    assert_eq!(points[0].start, range.start());
    assert_eq!(points[5].end, range.end());
}

#[tokio::test]
async fn pieces_join_into_one_series() {
    let d1 = TimeRange::market_day(date(2026, 1, 15));
    let d2 = TimeRange::market_day(date(2026, 1, 16));
    let server = serve(vec![ok(load(d1, 1)), ok(load(d2, 1))]).await;
    let range = TimeRange::market_days(date(2026, 1, 15), date(2026, 1, 16));
    let q = Query::actual_load(Area::FR, range).max_period(Resolution::Days(1));
    let series = server.client().build().unwrap().fetch(&q).await.unwrap();
    assert_eq!(series.len(), 1);
    assert_eq!(series[0].periods.len(), 2);
    assert_eq!(series[0].points().count(), 48);
    assert_eq!(series[0].gaps().count(), 0);
}

#[tokio::test]
async fn duplicate_identities_stay_separate() {
    let d1 = TimeRange::market_day(date(2026, 1, 15));
    let d2 = TimeRange::market_day(date(2026, 1, 16));
    let server = serve(vec![ok(load(d1, 2)), ok(load(d2, 1))]).await;
    let range = TimeRange::market_days(date(2026, 1, 15), date(2026, 1, 16));
    let q = Query::actual_load(Area::FR, range).max_period(Resolution::Days(1));
    let series = server.client().build().unwrap().fetch(&q).await.unwrap();
    assert_eq!(series.len(), 3, "an ambiguous identity is never joined");
}

#[tokio::test]
async fn a_period_too_long_is_split_and_remembered() {
    let too_long = Answer {
        status: 400,
        headers: vec![],
        body: ack(
            "Provided time interval (…) is larger than maximum allowed period 'P1M' for 'X:XML' export",
        ),
    };
    let mut answers = vec![too_long];
    // After the refusal: pieces of one UTC month each.
    let range = TimeRange::market_days(date(2026, 1, 1), date(2026, 3, 31));
    let pieces: Vec<_> = range.split(Resolution::Months(1)).collect();
    for p in &pieces {
        answers.push(ok(load(*p, 1)));
    }
    for p in &pieces {
        answers.push(ok(load(*p, 1)));
    }
    let server = serve(answers).await;
    let client = server.client().build().unwrap();
    let q = Query::raw(DocumentType::SystemTotalLoad, range).param("outBiddingZone_Domain", Area::FR.eic());
    let series = client.fetch(&q).await.unwrap();
    assert_eq!(series.len(), 1);
    assert_eq!(series[0].points().count() as i64, (range.end() - range.start()).as_hours());
    assert_eq!(server.seen().len(), 1 + pieces.len());
    // The next fetch of the item starts with months.
    client.fetch(&q).await.unwrap();
    assert_eq!(server.seen().len(), 1 + 2 * pieces.len());
}

#[tokio::test]
async fn bodies_over_the_limit_are_refused() {
    let server = serve(vec![ok(load(day(), 1))]).await;
    let client =
        server.client().limits(entsoe::xml::Limits::default().max_document_bytes(100)).build().unwrap();
    let err = client.fetch(&Query::actual_load(Area::FR, day())).await.unwrap_err();
    assert!(matches!(err, Error::Limit { limit: "max_document_bytes", .. }), "{err:?}");
}

#[tokio::test]
async fn plain_text_errors_keep_status_and_head() {
    let server =
        serve(vec![Answer { status: 404, headers: vec![], body: "404 page not found".into() }]).await;
    let err = server.client().build().unwrap().fetch(&Query::actual_load(Area::FR, day())).await.unwrap_err();
    assert!(matches!(&err, Error::Status { status: 404, head } if head == "404 page not found"), "{err:?}");
}

/// Every log event the client emits, captured as text: none carries the token.
#[cfg(feature = "tracing")]
#[tokio::test]
async fn log_events_do_not_carry_the_token() {
    #[derive(Clone, Default)]
    struct Capture(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for Capture {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let capture = Capture::default();
    let writer = capture.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    let retry = Answer { status: 503, headers: vec![("retry-after", "0".into())], body: "busy".into() };
    let refused = Answer {
        status: 401,
        headers: vec![],
        body: ack("Unauthorized. Missing or invalid security token."),
    };
    let server = serve(vec![retry, ok(load(day(), 1)), refused]).await;
    let client = server.client().build().unwrap();
    client.fetch(&Query::actual_load(Area::FR, day())).await.unwrap();
    client.fetch(&Query::actual_load(Area::FR, day())).await.unwrap_err();
    let unreachable = Client::builder()
        .token(TOKEN)
        .base_url("http://127.0.0.1:9/api")
        .allow_insecure_base_url(true)
        .max_retries(1)
        .build()
        .unwrap();
    unreachable.fetch(&Query::actual_load(Area::FR, day())).await.unwrap_err();

    let log = String::from_utf8(capture.0.lock().unwrap().clone()).unwrap();
    assert!(log.contains("request") && log.contains("retrying"), "{log}");
    assert!(!log.contains(TOKEN), "{log}");
}
