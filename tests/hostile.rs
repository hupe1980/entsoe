//! Hostile and broken input: every case is an error that names what is wrong, never a panic.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

use entsoe::Error;
use entsoe::xml::{self, Limits, Refusal, Response};

const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<GL_MarketDocument xmlns="urn:iec62325.351:tc57wg16:451-6:generationloaddocument:3:0">
<mRID>x</mRID><type>A75</type><process.processType>A16</process.processType>
<createdDateTime>2026-01-01T00:00:00Z</createdDateTime>
<time_Period.timeInterval><start>2025-12-31T23:00Z</start><end>2026-01-01T23:00Z</end></time_Period.timeInterval>"#;

/// A GL document with one series whose Period has `points` and the given extras.
fn doc(series_extra: &str, resolution: &str, end: &str, points: &str) -> String {
    format!(
        "{HEAD}<TimeSeries><mRID>1</mRID><businessType>A01</businessType>\
         <inBiddingZone_Domain.mRID codingScheme=\"A01\">10YFR-RTE------C</inBiddingZone_Domain.mRID>\
         <quantity_Measure_Unit.name>MAW</quantity_Measure_Unit.name>{series_extra}\
         <Period><timeInterval><start>2025-12-31T23:00Z</start><end>{end}</end></timeInterval>\
         <resolution>{resolution}</resolution>{points}</Period></TimeSeries></GL_MarketDocument>"
    )
}

fn pts(range: impl Iterator<Item = u32>) -> String {
    range.map(|p| format!("<Point><position>{p}</position><quantity>{p}</quantity></Point>")).collect()
}

fn read_all(text: &str) -> Result<Vec<entsoe::xml::Series>, Error> {
    xml::read(text.as_bytes())?.into_series()
}

fn err(text: &str) -> String {
    read_all(text).expect_err("must fail").to_string()
}

#[test]
fn a_valid_document_reads() {
    let s = read_all(&doc("", "PT60M", "2026-01-01T23:00Z", &pts(1..=24))).unwrap();
    assert_eq!(s[0].points().count(), 24);
}

#[test]
fn doctype_and_entities_are_refused() {
    let bomb = format!(
        "<?xml version=\"1.0\"?><!DOCTYPE lolz [<!ENTITY lol \"lol\"><!ENTITY lol2 \"&lol;&lol;\">]>{}",
        &doc("", "PT60M", "2026-01-01T23:00Z", &pts(1..=24))[39..]
    );
    assert!(err(&bomb).contains("DOCTYPE"), "{}", err(&bomb));
    let entity =
        doc("", "PT60M", "2026-01-01T23:00Z", &pts(1..=24)).replace("<mRID>x</mRID>", "<mRID>&lol;</mRID>");
    assert!(err(&entity).contains("entity"));
    // The predefined entities and character references are fine.
    let ok = doc("", "PT60M", "2026-01-01T23:00Z", &pts(1..=24))
        .replace("<mRID>1</mRID>", "<mRID>a&amp;b&#x41;</mRID>");
    assert_eq!(&*read_all(&ok).unwrap()[0].mrid, "a&bA");
}

#[test]
fn bounds_hold() {
    let deep =
        doc("<a><b><c><d><e><f><g>1</g></f></e></d></c></b></a>", "PT60M", "2026-01-01T23:00Z", &pts(1..=24));
    assert!(matches!(read_all(&deep), Err(Error::Limit { limit: "depth", .. })));
    let long = doc(&format!("<x>{}</x>", "a".repeat(5 * 1024)), "PT60M", "2026-01-01T23:00Z", &pts(1..=24));
    assert!(matches!(read_all(&long), Err(Error::Limit { limit: "text", .. })));
    let text = doc("", "PT60M", "2026-01-01T23:00Z", &pts(1..=24));
    let small = Limits::default().max_document_bytes(1_000);
    let r = xml::read_with(text.as_bytes(), small).and_then(Response::into_series);
    assert!(matches!(r, Err(Error::Limit { limit: "max_document_bytes", .. })), "{r:?}");
    // One A03 point claiming two years at PT1M: 1 051 200 positions > 999 999.
    let a03 = doc("<curveType>A03</curveType>", "PT1M", "2027-12-31T23:00Z", &pts(1..=1));
    assert!(matches!(read_all(&a03), Err(Error::Limit { limit: "positions", .. })), "{:?}", read_all(&a03));
    // max_points counts filled positions.
    let a03 = doc("<curveType>A03</curveType>", "PT1M", "2026-01-01T23:00Z", &pts(1..=1));
    let r =
        xml::read_with(a03.as_bytes(), Limits::default().max_points(1_000)).and_then(Response::into_series);
    assert!(matches!(r, Err(Error::Limit { limit: "max_points", .. })));
}

#[test]
fn meaning_is_never_guessed() {
    let end = "2026-01-01T23:00Z";
    let cases = [
        (doc("", "PT60M", end, &(pts(2..=2) + &pts(1..=1) + &pts(3..=24))), "backwards"),
        (doc("", "PT60M", end, &(pts(1..=2) + &pts(2..=24))), "repeated"),
        (doc("", "PT60M", end, &pts(1..=25)), "beyond"),
        (doc("", "PT60M", end, &(pts(1..=3) + &pts(5..=24))), "gap"),
        (doc("<curveType>A02</curveType>", "PT60M", end, &pts(1..=24)), "curve type A02"),
        (doc("", "PT60M", "2026-01-01T23:30Z", &pts(1..=24)), "whole number"),
        (doc("", "PT90X", end, &pts(1..=24)), "resolution"),
        (doc("", "PT60M", end, "<Point><quantity>1</quantity></Point>"), "without a position"),
        (doc("", "PT60M", end, "<Point><position>1</position></Point>"), "without a value"),
        (doc("", "PT60M", end, "<Point><position>1</position><quantity>1e5</quantity></Point>"), "decimal"),
        (
            doc("", "PT60M", end, "<Point><position>0</position><quantity>1</quantity></Point>"),
            "out of range",
        ),
        (
            doc(
                "<outBiddingZone_Domain.mRID codingScheme=\"A01\">10YFR-RTE------C</outBiddingZone_Domain.mRID>",
                "PT60M",
                end,
                &pts(1..=24),
            ),
            "exactly one",
        ),
    ];
    for (text, expected) in cases {
        let e = err(&text);
        assert!(e.contains(expected), "{expected}: {e}");
        assert!(e.contains("series 0"), "{e}");
    }
    // A01 with position 5 missing: the error names the series, the Period and the position.
    let e = err(&doc("", "PT60M", end, &(pts(1..=4) + &pts(6..=24))));
    assert!(e.contains("series 0") && e.contains("period 0") && e.contains("position 5"), "{e}");
    // Neither domain.
    let neither = doc("", "PT60M", end, &pts(1..=24)).replace(
        "<inBiddingZone_Domain.mRID codingScheme=\"A01\">10YFR-RTE------C</inBiddingZone_Domain.mRID>",
        "",
    );
    assert!(err(&neither).contains("exactly one"));
}

#[test]
fn what_is_not_a_data_document_is_named() {
    assert!(matches!(read_all("<html><body>404</body></html>"), Err(Error::UnknownRoot(r)) if r == "html"));
    assert!(
        matches!(read_all("404 page not found"), Err(Error::NotXml { head, .. }) if head == "404 page not found")
    );
    assert!(matches!(read_all(""), Err(Error::NotXml { .. })));
    assert!(matches!(xml::read(&b"PK\x03\x04rest"[..]), Err(Error::UnexpectedZip)));
    let malformed = doc("", "PT60M", "2026-01-01T23:00Z", &pts(1..=24)).replace("</mRID>", "</type>");
    assert!(err(&malformed).contains("malformed"), "{}", err(&malformed));
    assert!(err("<a/><b/>").contains("root"));
}

#[test]
fn acknowledgements_are_classified() {
    let ack = |text: &str| {
        format!(
            "<Acknowledgement_MarketDocument xmlns=\"urn:iec62325.351:tc57wg16:451-1:acknowledgementdocument:7:0\">\
             <mRID>9cf7daaa-66be-4</mRID><createdDateTime>2026-12-06T10:00:00Z</createdDateTime>\
             <Reason><code>999</code><text>{text}</text></Reason></Acknowledgement_MarketDocument>"
        )
    };
    match xml::read(ack("No matching data found for Data item ACTUAL_TOTAL_LOAD").as_bytes()).unwrap() {
        Response::NoData(a) => assert_eq!(a.code.as_str(), "999"),
        other => panic!("{other:?}"),
    }
    let refusal = |text: &str| match xml::read(ack(text).as_bytes()).unwrap() {
        Response::Refused(a) => a.refusal,
        other => panic!("{other:?}"),
    };
    assert_eq!(refusal("Unauthorized. Missing or invalid security token."), Refusal::Unauthorized);
    assert_eq!(
        refusal(
            "Provided time interval (2022-02-28T23:00:00Z - 2022-05-30T22:00:00Z) is larger than maximum allowed \
             period 'P1M' for 'ACTUAL_TOTAL_LOAD_R3:XML' export"
        ),
        Refusal::PeriodTooLong { max: Some(entsoe::Resolution::Months(1)) }
    );
    assert_eq!(
        refusal("The number of instances (365) exceeds the allowed maximum (100)."),
        Refusal::TooMuchData { allowed: Some(100) }
    );
    assert!(matches!(
        refusal("Requester banned until 2026-12-06T10:10:00Z"),
        Refusal::RateLimited { until: Some(_) }
    ));
    assert_eq!(refusal("something new"), Refusal::Other);
    // The refusal text is escaped and bounded.
    let Response::Refused(a) = xml::read(ack(&"\u{1b}[31m".repeat(100)).as_bytes()).unwrap() else {
        panic!()
    };
    assert!(a.text.len() <= 210 && !a.text.contains('\u{1b}'));
}

#[test]
fn quoted_input_is_escaped_and_bounded() {
    let root = format!("<{}/>", "evil\u{7f}".repeat(100));
    if let Err(Error::UnknownRoot(r)) = read_all(&root) {
        assert!(r.len() <= 210, "{}", r.len());
    }
    // A long root name cut inside a multi-byte character (found by fuzzing).
    let root = format!("<{}é/>", "a".repeat(99));
    assert!(matches!(read_all(&root), Err(Error::UnknownRoot(_))));
    let crash = std::fs::read("tests/fixtures/hostile/root-char-boundary.bin").unwrap();
    let _ = xml::read(&crash[..]).and_then(Response::into_series);
    let body = format!("\u{1b}]0;title\u{7}{}", "x".repeat(1000));
    let Err(Error::NotXml { head, .. }) = read_all(&body) else { panic!() };
    assert!(!head.contains('\u{1b}') && head.len() <= 210);
}

#[test]
fn truncation_at_every_offset_is_an_error_not_a_panic() {
    let text = std::fs::read("tests/fixtures/guide/12.1.D_Energy_Prices.xml").unwrap();
    for cut in 0..text.len().min(4000) {
        let _ = xml::read(&text[..cut]).and_then(Response::into_series);
    }
    for cut in (4000..text.len()).step_by(97) {
        assert!(xml::read(&text[..cut]).and_then(Response::into_series).is_err());
    }
}
