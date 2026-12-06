//! The ESS 2.3 schedule writer: the same bytes as the writer it replaces, every profile rule,
//! and no panic on extreme input.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::arithmetic_side_effects, clippy::panic)]

use entsoe::Eic;
use entsoe::jiff::Timestamp;
use entsoe::jiff::civil::{Date, date};
use entsoe::schedule::{Quantity, ScheduleError, ScheduleMessage, TradeSeries, delivery_window};
use std::path::Path;

fn eic(s: &str) -> Eic {
    s.parse().unwrap()
}

fn at(s: &str) -> Timestamp {
    s.parse().unwrap()
}

fn golden(name: &str) -> String {
    std::fs::read_to_string(Path::new("tests/golden/schedule").join(name)).unwrap()
}

fn kw(n: u64) -> Quantity {
    Quantity::from_kw(n).unwrap()
}

/// mako `entsoe-edi`'s unit-test schedule.
fn schedule() -> ScheduleMessage {
    let sender = eic("11XSUEDWESTSTRO8");
    ScheduleMessage {
        id: "Msg".into(),
        revision: 2,
        sender,
        receiver: eic("10XDE-EON-NETZ-C"),
        area: eic("10YDE-EON------1"),
        day: date(2026, 3, 29),
        created_at: at("2026-03-28T11:22:00Z"),
        series: vec![TradeSeries {
            id: "Sale".into(),
            revision: 1,
            delivering: sender,
            receiving: eic("11XENERGIE2----H"),
            quantities: vec![kw(1); 92],
        }],
    }
}

#[test]
fn the_example_is_byte_identical_to_the_writer_it_replaces() {
    let sender = eic("11XSUEDWESTSTRO8");
    let message = ScheduleMessage {
        id: "Schedule20260329".into(),
        revision: 1,
        receiver: eic("10XDE-EON-NETZ-C"),
        area: eic("10YDE-EON------1"),
        sender,
        day: date(2026, 3, 29),
        created_at: at("2026-03-28T12:00:00Z"),
        series: vec![TradeSeries {
            id: "Trade1".into(),
            revision: 1,
            delivering: sender,
            receiving: eic("11XENERGIE2----H"),
            quantities: vec![kw(3_500_043); 92],
        }],
    };
    assert_eq!(message.to_xml().unwrap(), golden("internal_trade.xml"));
}

/// The three days of mako `entsoe-edi`'s integration test: spring forward, summer, fall back.
#[test]
fn the_three_days_are_byte_identical_with_every_quarter_hour_and_direction() {
    for (day, slots, interval) in [
        (date(2026, 3, 29), 92, "2026-03-28T23:00Z/2026-03-29T22:00Z"),
        (date(2026, 7, 1), 96, "2026-06-30T22:00Z/2026-07-01T22:00Z"),
        (date(2026, 10, 25), 100, "2026-10-24T22:00Z/2026-10-25T23:00Z"),
    ] {
        let seller = eic("11XBK-LF-------9");
        // mako's message id: the day's Julian day number.
        let julian = day.since(date(-4713, 11, 24)).unwrap().get_days();
        let created = format!("{}T02:04:05Z", day.yesterday().unwrap());
        let xml = ScheduleMessage {
            id: format!("TradeDay{}", julian),
            revision: 7,
            sender: seller,
            receiver: eic("10XDE-EON-NETZ-C"),
            area: eic("10YDE-EON------1"),
            day,
            created_at: at(&created),
            series: vec![TradeSeries {
                id: "Trade01".into(),
                revision: 7,
                delivering: seller,
                receiving: eic("11XBK-STD------Y"),
                quantities: (1..=slots).map(kw).collect(),
            }],
        }
        .to_xml()
        .unwrap();
        assert_eq!(xml, golden(&format!("{day}.xml")), "{day}");
        assert_eq!(xml.matches("<Interval>").count(), slots as usize);
        assert_eq!(xml.matches(interval).count(), 2, "message and Period interval");
        assert!(
            xml.contains(
                r#"<InParty v="11XBK-STD------Y" codingScheme="A01"/><OutParty v="11XBK-LF-------9""#
            )
        );
    }
}

#[test]
fn ids_and_revisions_must_fit_the_wire_fields() {
    let mut doc = schedule();
    for invalid in ["", "one two", "A&B", "A\"B", "A<B", "ä", &"Z".repeat(36)] {
        doc.id = invalid.into();
        assert_eq!(doc.to_xml(), Err(ScheduleError::InvalidId("message ID")));
    }
    doc.id = "A".repeat(35);
    doc.series[0].id = "bad/id".into();
    assert_eq!(doc.to_xml(), Err(ScheduleError::InvalidId("series ID")));
    doc.series[0].id = "a9".repeat(17);
    for (message, series) in [(0, 1), (1000, 1), (2, 0), (2, 3)] {
        doc.revision = message;
        doc.series[0].revision = series;
        assert!(matches!(doc.to_xml(), Err(ScheduleError::InvalidRevision { .. })), "{message} {series}");
    }
    doc.revision = 999;
    doc.series[0].revision = 999;
    assert!(doc.to_xml().is_ok());
}

#[test]
fn header_and_trade_parties_have_distinct_roles() {
    let wrong = |doc: ScheduleMessage, role: &str| match doc.to_xml() {
        Err(ScheduleError::WrongCode { role: r, .. }) => assert_eq!(r, role),
        other => panic!("{role}: {other:?}"),
    };
    let mut doc = schedule();
    doc.receiver = eic("10YDE-EON------1");
    wrong(doc, "receiver");
    let mut doc = schedule();
    doc.area = eic("11YN-0000-0001-Q");
    wrong(doc, "area");
    let mut doc = schedule();
    doc.series[0].receiving = eic("10YDE-EON------1");
    wrong(doc, "receiving");
    let mut doc = schedule();
    doc.series[0].receiving = doc.sender;
    assert!(matches!(doc.to_xml(), Err(ScheduleError::InvalidParties(_))));
    let mut doc = schedule();
    doc.sender = eic("11XENAGISME----J");
    assert!(matches!(doc.to_xml(), Err(ScheduleError::InvalidParties(_))));
}

#[test]
fn a_mistyped_code_is_refused_by_its_check_character() {
    for (field, code) in
        [("sender", "11XSUEDWESTSTRO9"), ("receiver", "10XDE-EON-NETZ-D"), ("area", "10YDE-EON------2")]
    {
        let mut doc = schedule();
        match field {
            "sender" => {
                doc.sender = eic(code);
                doc.series[0].delivering = eic(code);
            }
            "receiver" => doc.receiver = eic(code),
            _ => doc.area = eic(code),
        }
        let err = doc.to_xml().unwrap_err();
        assert!(matches!(&err, ScheduleError::WrongCode { role, .. } if *role == field), "{err:?}");
        assert!(err.to_string().contains(code), "{err}");
    }
}

#[test]
fn delivery_days_stay_inside_the_qualified_schema_range() {
    assert_eq!(
        delivery_window(date(2000, 1, 1)),
        Err(ScheduleError::DayOutsideSchemaRange(date(2000, 1, 1)))
    );
    for day in [date(2000, 1, 2), date(2100, 1, 1)] {
        let w = delivery_window(day).unwrap();
        assert_eq!(w.end().duration_since(w.start()).as_hours(), 24);
    }
    assert!(delivery_window(date(2100, 1, 2)).is_err());
    assert!(delivery_window(Date::MAX).is_err());
    assert!(delivery_window(Date::MIN).is_err());
}

#[test]
fn a_complete_day_is_required_even_for_an_explicit_zero() {
    let mut doc = schedule();
    doc.series[0].quantities.pop();
    assert!(matches!(doc.to_xml(), Err(ScheduleError::IntervalCount { expected: 92, actual: 91, .. })));
    doc.series[0].quantities.extend([Quantity::ZERO; 2]);
    assert!(matches!(doc.to_xml(), Err(ScheduleError::IntervalCount { expected: 92, actual: 93, .. })));
    doc.series.clear();
    assert_eq!(doc.to_xml(), Err(ScheduleError::EmptySchedule));
}

#[test]
fn a_bilateral_trade_has_at_most_one_flow_per_position() {
    let mut doc = schedule();
    doc.series.push(doc.series[0].clone());
    assert!(matches!(doc.to_xml(), Err(ScheduleError::DuplicateId(_))));
    doc.series[1].id = "Return".into();
    assert!(matches!(doc.to_xml(), Err(ScheduleError::DuplicateTrade(_))));
    let reverse = &mut doc.series[1];
    std::mem::swap(&mut reverse.receiving, &mut reverse.delivering);
    reverse.quantities.fill(Quantity::ZERO);
    reverse.quantities[91] = kw(1);
    assert!(matches!(doc.to_xml(), Err(ScheduleError::OverlappingFlows { position: 92, .. })));
    doc.series[0].quantities[91] = Quantity::ZERO;
    let xml = doc.to_xml().unwrap();
    assert_eq!(xml.matches("<ScheduleTimeSeries>").count(), 2);
    assert_eq!(doc.to_xml().unwrap(), xml, "deterministic");
}

#[test]
fn the_creation_time_is_utc_to_whole_seconds() {
    let mut doc = schedule();
    doc.created_at = at("2026-03-28T13:22:07.999+02:00");
    assert!(doc.to_xml().unwrap().contains(r#"<MessageDateTime v="2026-03-28T11:22:07Z"/>"#));
    doc.created_at = Timestamp::MIN;
    assert_eq!(doc.to_xml(), Err(ScheduleError::InvalidTime("message timestamp")));
    doc.created_at = Timestamp::MAX;
    assert!(doc.to_xml().is_ok());
}

#[test]
fn extreme_input_is_written_or_refused_never_a_panic() {
    let mut doc = schedule();
    doc.series[0].quantities = vec![Quantity::from_kw(9_999_999_999_999_999).unwrap(); 92];
    assert!(doc.to_xml().unwrap().contains(r#"<Qty v="9999999999999.999"/>"#));
    doc.series[0].quantities = vec![Quantity::ZERO; 10_000];
    assert!(matches!(doc.to_xml(), Err(ScheduleError::IntervalCount { actual: 10_000, .. })));
    for day in [Date::MIN, Date::MAX, date(1999, 12, 31), date(2099, 12, 31)] {
        doc.day = day;
        let _ = doc.to_xml();
    }
}
