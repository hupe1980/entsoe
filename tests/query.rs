//! Queries against the API guide's own requests.
#![allow(clippy::arithmetic_side_effects, clippy::unwrap_used, clippy::indexing_slicing)]

use entsoe::jiff::Timestamp;
use entsoe::jiff::civil::date;
use entsoe::{Area, DocumentType, Eic, PsrType, Query, Request, TimeRange};
use std::collections::BTreeMap;

fn params(r: &Request) -> BTreeMap<String, String> {
    let (_, q) = r.url().split_once('?').unwrap();
    q.split('&').map(|kv| kv.split_once('=').unwrap()).map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn guide(query: &str) -> BTreeMap<String, String> {
    query
        .split('&')
        .map(|kv| kv.split_once('=').unwrap())
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn utc_plus_one_month(t: Timestamp) -> Timestamp {
    use entsoe::jiff::ToSpan;
    use entsoe::jiff::tz::TimeZone;
    TimeZone::UTC.to_timestamp(TimeZone::UTC.to_datetime(t).checked_add(1.month()).unwrap()).unwrap()
}

fn ts(s: &str) -> Timestamp {
    s.parse().unwrap()
}

fn range(a: &str, b: &str) -> TimeRange {
    TimeRange::new(ts(a), ts(b)).unwrap()
}

#[test]
fn day_ahead_prices_match_the_guide_plus_the_coupling() {
    // 12.1.D: documentType=A44&periodStart=202407272200&periodEnd=202407282200&out_Domain=…&in_Domain=…
    let q = Query::day_ahead_prices(Area::AT, range("2024-07-27T22:00:00Z", "2024-07-28T22:00:00Z"));
    let mut expected = guide(
        "documentType=A44&periodStart=202407272200&periodEnd=202407282200\
         &out_Domain=10YAT-APG------L&in_Domain=10YAT-APG------L",
    );
    // The day-ahead contract, and for AT the coupling's sequence (not the second auction).
    expected.insert("contract_MarketAgreement.type".into(), "A01".into());
    expected.insert("classificationSequence_AttributeInstanceComponent.position".into(), "1".into());
    let requests: Vec<_> = q.requests().collect();
    assert_eq!(requests.len(), 1);
    assert_eq!(params(&requests[0]), expected);
}

#[test]
fn sequence_only_for_de_lu_and_at() {
    let day = TimeRange::market_day(date(2026, 12, 5));
    let seq = "classificationSequence_AttributeInstanceComponent.position";
    for area in Area::all() {
        let p = params(&Query::day_ahead_prices(*area, day).requests().next().unwrap());
        let expected = *area == Area::DE_LU || *area == Area::AT;
        assert_eq!(p.contains_key(seq), expected, "{area}");
    }
    let p = params(&Query::day_ahead_prices(Area::DE_LU, day).sequence(2).requests().next().unwrap());
    assert_eq!(p[seq], "2");
    let p = params(&Query::day_ahead_prices(Area::DE_LU, day).all_sequences().requests().next().unwrap());
    assert!(!p.contains_key(seq));
}

#[test]
fn actual_load_matches_the_guide() {
    let q = Query::actual_load(Area::CZ, range("2023-03-03T00:00:00Z", "2023-03-06T00:00:00Z"));
    assert_eq!(
        params(&q.requests().next().unwrap()),
        guide(
            "documentType=A65&processType=A16&outBiddingZone_Domain=10YCZ-CEPS-----N\
             &periodStart=202303030000&periodEnd=202303060000"
        )
    );
}

#[test]
fn generation_per_type_matches_the_guide() {
    let eic: Eic = "10Y1001A1001A83F".parse().unwrap();
    let q = Query::generation_per_type(eic, range("2023-08-15T22:00:00Z", "2023-08-16T22:00:00Z"));
    assert_eq!(
        params(&q.requests().next().unwrap()),
        guide(
            "documentType=A75&processType=A16&in_Domain=10Y1001A1001A83F&periodStart=202308152200&periodEnd=202308162200"
        )
    );
    let p = params(&q.psr_type(PsrType::SolarUnspecified).requests().next().unwrap());
    assert_eq!(p["psrType"], "B16");
}

#[test]
fn raw_queries_take_any_parameter() {
    let q = Query::raw(DocumentType::Other("A99".parse().unwrap()), TimeRange::market_day(date(2026, 1, 1)))
        .param("biddingZone_Domain", Area::FR.eic())
        .param("weird", "a b&c=d")
        .param("periodStart", "ignored")
        .param("offset", "ignored");
    let r = q.requests().next().unwrap();
    assert!(r.url().contains("documentType=A99"));
    assert!(r.url().contains("weird=a%20b%26c%3Dd"));
    assert_eq!(r.url().matches("periodStart=").count(), 1);
    assert!(!r.url().contains("offset"));
}

#[test]
fn pieces_follow_each_items_longest_period() {
    let three_years = TimeRange::market_days(date(2023, 1, 1), date(2025, 12, 31));
    assert_eq!(Query::day_ahead_prices(Area::FR, three_years).requests().count(), 3);
    // Months counted in UTC: every CET month starting at 23:00 on the last day of a shorter
    // month needs a second request.
    let n = Query::actual_load(Area::FR, three_years).requests().count();
    assert!((36..=48).contains(&n), "{n}");
    let pieces: Vec<_> = Query::actual_load(Area::FR, three_years).requests().map(|r| r.range()).collect();
    assert_eq!(pieces.first().unwrap().start(), three_years.start());
    assert_eq!(pieces.last().unwrap().end(), three_years.end());
    for w in pieces.windows(2) {
        assert_eq!(w[0].end(), w[1].start(), "pieces abut");
        assert!(utc_plus_one_month(w[0].start()) >= w[0].end(), "no piece is longer than P1M in UTC");
    }
}

#[test]
fn november_is_one_request_and_december_two() {
    // November 2026 in CET: 2026-10-31T23:00Z to 2026-11-30T23:00Z, exactly P1M in UTC.
    let nov = TimeRange::market_days(date(2026, 11, 1), date(2026, 11, 30));
    assert_eq!(Query::actual_load(Area::FR, nov).requests().count(), 1);
    // December: 2026-11-30T23:00Z + P1M = 2026-12-30T23:00Z, one day short.
    let dec = TimeRange::market_days(date(2026, 12, 1), date(2026, 12, 31));
    assert_eq!(Query::actual_load(Area::FR, dec).requests().count(), 2);
}

#[test]
fn the_2025_04_30_case_is_two_pieces() {
    // 2025-04-30T22:00Z (May 1 CEST) to 2025-06-01T22:00Z is longer than one UTC month.
    let r = range("2025-04-30T22:00:00Z", "2025-06-01T22:00:00Z");
    let pieces: Vec<_> = Query::generation_per_type(Area::DE_LU, r).requests().map(|r| r.range()).collect();
    assert_eq!(pieces.len(), 2);
    assert_eq!(pieces[0].end(), ts("2025-05-30T22:00:00Z"));
}

#[test]
fn no_url_carries_a_token() {
    let q =
        Query::generation_per_type(Area::DE_LU, TimeRange::market_days(date(2024, 1, 1), date(2024, 12, 31)));
    for r in q.requests() {
        let lower = r.url().to_ascii_lowercase();
        assert!(!lower.contains("token"), "{}", r.url());
        assert!(r.url().starts_with(entsoe::BASE_URL));
        assert!(r.query().starts_with('?'));
        let paged = r.with_offset(100).with_offset(200);
        assert!(paged.url().ends_with("&offset=200"));
        assert_eq!(paged.url().matches("offset").count(), 1);
    }
}
