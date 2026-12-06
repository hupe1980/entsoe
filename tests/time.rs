//! Market days against the time zone database; resolutions; splitting.
#![allow(clippy::arithmetic_side_effects, clippy::unwrap_used, clippy::indexing_slicing)]

use entsoe::jiff::civil::{Date, date};
use entsoe::jiff::tz::TimeZone;
use entsoe::jiff::{Timestamp, ToSpan};
use entsoe::{Resolution, TimeRange};

#[test]
fn every_market_day_1996_to_2100_is_the_brussels_day() {
    let brussels = TimeZone::get("Europe/Brussels").unwrap();
    let mut d: Date = date(1996, 1, 1);
    while d <= date(2100, 12, 31) {
        let day = TimeRange::market_day(d);
        let start = d.to_zoned_datetime(brussels.clone()).unwrap().timestamp();
        let end = d.tomorrow().unwrap().to_zoned_datetime(brussels.clone()).unwrap().timestamp();
        assert_eq!((day.start(), day.end()), (start, end), "{d}");
        d = d.tomorrow().unwrap();
    }
}

#[test]
fn market_days_are_inclusive_and_swap() {
    let r = TimeRange::market_days(date(2026, 1, 31), date(2026, 1, 1));
    assert_eq!(r, TimeRange::market_days(date(2026, 1, 1), date(2026, 1, 31)));
    assert_eq!(r.end(), TimeRange::market_day(date(2026, 1, 31)).end());
}

#[test]
fn new_needs_order_and_whole_minutes() {
    let a: Timestamp = "2026-01-01T00:00:00Z".parse().unwrap();
    assert!(TimeRange::new(a, a).is_err());
    assert!(TimeRange::new(a, a + 30.seconds()).is_err());
    assert!(TimeRange::new(a, a + 1.minute()).is_ok());
}

#[test]
fn resolutions_round_trip() {
    for s in ["PT4S", "PT1M", "PT15M", "PT30M", "PT60M", "PT1H", "P1D", "P7D", "P1W", "P1M", "P3M", "P1Y"] {
        let r: Resolution = s.parse().unwrap();
        assert_eq!(r.to_string(), s);
    }
    for bad in ["", "P", "PT", "PT0M", "P1H", "PT1D", "PT1.5M", "PT1H30M", "pt15m", "PT-1M", "PT99999999999M"]
    {
        assert!(bad.parse::<Resolution>().is_err(), "{bad}");
    }
}

#[test]
fn advance_steps_in_the_local_calendar_from_local_midnights() {
    let jan_1: Timestamp = "2025-12-31T23:00:00Z".parse().unwrap(); // midnight CET
    let m = Resolution::Months(1);
    assert_eq!(m.advance(jan_1, 1).unwrap().to_string(), "2026-01-31T23:00:00Z");
    assert_eq!(m.advance(jan_1, 3).unwrap().to_string(), "2026-03-31T22:00:00Z"); // midnight CEST
    assert_eq!(Resolution::Years(1).advance(jan_1, 1).unwrap().to_string(), "2026-12-31T23:00:00Z");
    // P1D across the change to summer time: 23 hours.
    let mar_29: Timestamp = "2026-03-28T23:00:00Z".parse().unwrap();
    assert_eq!(Resolution::Days(1).advance(mar_29, 1).unwrap().to_string(), "2026-03-29T22:00:00Z");
    // A week from a UK midnight in summer.
    let uk: Timestamp = "2026-10-24T23:00:00Z".parse().unwrap();
    assert_eq!(Resolution::Weeks(1).advance(uk, 1).unwrap().to_string(), "2026-11-01T00:00:00Z");
    // Not a local midnight: UTC.
    let noon: Timestamp = "2026-01-31T12:00:00Z".parse().unwrap();
    assert_eq!(m.advance(noon, 1).unwrap().to_string(), "2026-02-28T12:00:00Z");
    // Huge steps fail instead of overflowing.
    assert_eq!(Resolution::Years(u32::MAX).advance(jan_1, u32::MAX), None);
    assert_eq!(Resolution::Weeks(u32::MAX).advance(jan_1, u32::MAX), None);
    assert_eq!(Resolution::Seconds(u32::MAX).advance(jan_1, u32::MAX), None);
}

#[test]
fn count_needs_whole_steps_or_one_short_step() {
    let day = TimeRange::market_day(date(2026, 3, 29));
    assert_eq!(Resolution::PT15M.count(day), Some(92));
    assert_eq!(Resolution::PT60M.count(TimeRange::market_day(date(2026, 10, 25))), Some(25));
    assert_eq!(
        Resolution::Days(1).count(TimeRange::market_days(date(2026, 3, 23), date(2026, 3, 29))),
        Some(7)
    );
    // A year's value published over one day.
    assert_eq!(Resolution::Years(1).count(day), Some(1));
    let odd = TimeRange::new(day.start(), day.start() + 25.minutes()).unwrap();
    assert_eq!(Resolution::PT15M.count(odd), None);
}

#[test]
fn split_tiles_the_range() {
    let r = TimeRange::market_days(date(2020, 2, 29), date(2027, 7, 13));
    for max in [Resolution::Months(1), Resolution::Years(1), Resolution::Days(3)] {
        let pieces: Vec<_> = r.split(max).collect();
        assert_eq!(pieces.first().unwrap().start(), r.start());
        assert_eq!(pieces.last().unwrap().end(), r.end());
        assert!(pieces.windows(2).all(|w| w[0].end() == w[1].start()));
    }
}
