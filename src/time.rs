//! Time ranges and resolutions.
#![allow(
    clippy::arithmetic_side_effects,
    reason = "calendar arithmetic on days and seconds within jiff's range; the one unbounded input, a step count, is range-checked in `advance`"
)]

use crate::ParseError;
use core::fmt;
use core::str::FromStr;
use jiff::civil::Date;
#[cfg(feature = "transparency")]
use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};

/// A half-open range `[start, end)` of instants, `start < end`, both on whole minutes.
///
/// ```
/// use entsoe::TimeRange;
/// use entsoe::jiff::civil::date;
///
/// // The market day 2026-03-29 (CET to CEST) has 23 hours.
/// let day = TimeRange::market_day(date(2026, 3, 29));
/// assert_eq!(day.start().to_string(), "2026-03-28T23:00:00Z");
/// assert_eq!(day.end().to_string(), "2026-03-29T22:00:00Z");
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct TimeRange {
    start: Timestamp,
    end: Timestamp,
}

const MINUTE: i64 = 60;
const DAY: i64 = 86_400;

impl TimeRange {
    /// The range `[start, end)`. Fails unless `start < end` and both are on whole minutes, as the
    /// platform's query parameters are.
    pub fn new(start: Timestamp, end: Timestamp) -> Result<Self, ParseError> {
        let whole = |t: Timestamp| t.subsec_nanosecond() == 0 && t.as_second().rem_euclid(MINUTE) == 0;
        if start >= end {
            return Err(ParseError::new("time range with start before end"));
        }
        if !whole(start) || !whole(end) {
            return Err(ParseError::new("time range on whole minutes"));
        }
        Ok(TimeRange { start, end })
    }

    /// Without the whole-minute rule: for Periods read from documents.
    pub(crate) fn exact(start: Timestamp, end: Timestamp) -> Option<Self> {
        (start < end).then_some(TimeRange { start, end })
    }

    /// The market day `date`: from midnight to midnight in Central European Time, with the EU's
    /// summer time rule (since 1996: last Sunday of March to last Sunday of October). 23, 24 or
    /// 25 hours. No time zone database is needed.
    ///
    /// Dates at the very ends of `jiff`'s range saturate to its limits.
    pub fn market_day(date: Date) -> Self {
        let start = cet_midnight(date);
        let end = match date.tomorrow() {
            Ok(next) => cet_midnight(next),
            Err(_) => start.checked_add(Span::new().hours(24)).unwrap_or(Timestamp::MAX),
        };
        match TimeRange::exact(start, end) {
            Some(r) => r,
            None => TimeRange { start: Timestamp::MIN, end: Timestamp::MAX },
        }
    }

    /// The market days `first` to `last`, both included. Reversed dates are swapped.
    pub fn market_days(first: Date, last: Date) -> Self {
        let (a, b) = if first <= last { (first, last) } else { (last, first) };
        TimeRange { start: TimeRange::market_day(a).start, end: TimeRange::market_day(b).end }
    }

    /// The first instant.
    pub fn start(&self) -> Timestamp {
        self.start
    }

    /// The instant after the last.
    pub fn end(&self) -> Timestamp {
        self.end
    }

    /// Whether `t` is in the range.
    pub fn contains(&self, t: Timestamp) -> bool {
        self.start <= t && t < self.end
    }

    /// The overlap of two ranges, if any.
    pub fn intersect(&self, other: TimeRange) -> Option<TimeRange> {
        TimeRange::exact(self.start.max(other.start), self.end.min(other.end))
    }

    /// The range cut into pieces of at most `max`, counted from each piece's start in UTC, the
    /// way the platform checks a request's length: `[s, s + max)`, then from where that piece
    /// ended. The last piece ends at `end`.
    ///
    /// Because the platform adds calendar months in UTC, a month in Central European Time does
    /// not always fit one `P1M` request: March starts on 28 February at 23:00 UTC, and one month
    /// later is 28 March at 23:00 UTC.
    ///
    /// ```
    /// use entsoe::{Resolution, TimeRange};
    /// use entsoe::jiff::civil::date;
    ///
    /// let q2 = TimeRange::market_days(date(2026, 4, 1), date(2026, 6, 30));
    /// assert_eq!(q2.split(Resolution::Months(1)).count(), 3);
    /// let q1 = TimeRange::market_days(date(2026, 1, 1), date(2026, 3, 31));
    /// assert_eq!(q1.split(Resolution::Months(1)).count(), 4);
    /// ```
    pub fn split(&self, max: Resolution) -> impl Iterator<Item = TimeRange> {
        let end = self.end;
        let mut next = Some(self.start);
        core::iter::from_fn(move || {
            let start = next?;
            let stop = max.advance_utc(start, 1).map_or(end, |t| t.min(end));
            next = (stop < end).then_some(stop);
            TimeRange::exact(start, stop)
        })
    }
}

impl fmt::Display for TimeRange {
    /// `2026-03-28T23:00:00Z/2026-03-29T22:00:00Z`, the ISO 8601 interval.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.start, self.end)
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for TimeRange {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        struct Raw {
            start: Timestamp,
            end: Timestamp,
        }
        let r = Raw::deserialize(d)?;
        TimeRange::new(r.start, r.end).map_err(serde::de::Error::custom)
    }
}

#[cfg(feature = "transparency")]
/// Write `t` as the platform's query form `yyyyMMddHHmm` (UTC).
pub(crate) fn write_query_time(out: &mut impl fmt::Write, t: Timestamp) -> fmt::Result {
    let dt = TimeZone::UTC.to_datetime(t);
    write!(out, "{:04}{:02}{:02}{:02}{:02}", dt.year(), dt.month(), dt.day(), dt.hour(), dt.minute())
}

/// The instant of local midnight on `date` in CET/CEST.
fn cet_midnight(date: Date) -> Timestamp {
    let days = days_from_civil(i64::from(date.year()), i64::from(date.month()), i64::from(date.day()));
    let seconds = local_midnight(days, 1);
    Timestamp::from_second(seconds).unwrap_or(if seconds < 0 { Timestamp::MIN } else { Timestamp::MAX })
}

/// Whether EU summer time is in force at the instant `t` (seconds since the epoch): from 01:00
/// UTC on the last Sunday of March to 01:00 UTC on the last Sunday of October, in every EU zone.
fn summer_time(t: i64) -> bool {
    let (y, _, _) = civil_from_days(t.div_euclid(DAY));
    let begin = last_sunday(y, 3).saturating_mul(DAY).saturating_add(3_600);
    let end = last_sunday(y, 10).saturating_mul(DAY).saturating_add(3_600);
    begin <= t && t < end
}

/// The UTC instant (seconds) of local midnight starting day `days` in the European zone with
/// standard offset `zone` hours (0 Western, 1 Central, 2 Eastern), with EU summer time.
fn local_midnight(days: i64, zone: i64) -> i64 {
    let standard = days.saturating_mul(DAY).saturating_sub(zone * 3_600);
    if summer_time(standard) { standard.saturating_sub(3_600) } else { standard }
}

/// If `t` is local midnight in Western, Central or Eastern European time (with EU summer time),
/// the zone's standard offset in hours and the local day (days since the epoch).
fn european_midnight(t: Timestamp) -> Option<(i64, i64)> {
    if t.subsec_nanosecond() != 0 {
        return None;
    }
    let secs = t.as_second();
    let summer = i64::from(summer_time(secs));
    [1, 0, 2].into_iter().find_map(|zone| {
        let local = secs.checked_add((zone + summer) * 3_600)?;
        (local.rem_euclid(DAY) == 0).then_some((zone, local.div_euclid(DAY)))
    })
}

/// Days since 1970-01-01 of the last Sunday of month `m` (which has 31 days: March, October).
fn last_sunday(y: i64, m: i64) -> i64 {
    let last = days_from_civil(y, m, 31);
    // 1970-01-01 was a Thursday; Sunday is 3 days later.
    last - (last - 3).rem_euclid(7)
}

/// (year, month, day) of the day `days` since 1970-01-01, after Howard Hinnant's
/// `civil_from_days`.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        2 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days since 1970-01-01 (proleptic Gregorian), after Howard Hinnant's `days_from_civil`.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(feature = "transparency")]
/// Parse the platform's instants: `2024-07-27T22:00Z`, `2024-10-01T15:07:18Z`, with optional
/// fractional seconds. UTC only.
pub(crate) fn parse_timestamp(s: &str) -> Option<Timestamp> {
    let s = s.strip_suffix('Z')?;
    let (date, time) = s.split_once('T')?;
    let mut d = date.splitn(3, '-');
    let y: i16 = num(d.next()?, 4)?.try_into().ok()?;
    let mo: i8 = num(d.next()?, 2)?.try_into().ok()?;
    let da: i8 = num(d.next()?, 2)?.try_into().ok()?;
    let mut t = time.splitn(3, ':');
    let h: i8 = num(t.next()?, 2)?.try_into().ok()?;
    let mi: i8 = num(t.next()?, 2)?.try_into().ok()?;
    let (sec, nanos) = match t.next() {
        None => (0, 0),
        Some(sec) => {
            let (whole, frac) = sec.split_once('.').unwrap_or((sec, ""));
            let mut nanos: i32 = 0;
            if !frac.is_empty() {
                if frac.len() > 9 || !frac.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                for b in frac.bytes().chain(core::iter::repeat(b'0')).take(9) {
                    nanos = nanos.checked_mul(10)?.checked_add(i32::from(b - b'0'))?;
                }
            }
            (num(whole, 2)?.try_into().ok()?, nanos)
        }
    };
    let dt = DateTime::new(y, mo, da, h, mi, sec, nanos).ok()?;
    TimeZone::UTC.to_timestamp(dt).ok()
}

#[cfg(feature = "transparency")]
fn num(s: &str, digits: usize) -> Option<i32> {
    if s.len() != digits || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

/// The length of a Period's step: an ISO 8601 duration of one unit.
///
/// The wire form round-trips: `PT60M` is `Minutes(60)` and `PT1H` is `Hours(1)`; they step by the
/// same amount but are different values. Months and years step in calendar arithmetic in UTC.
///
/// ```
/// use entsoe::Resolution;
/// let r: Resolution = "PT15M".parse().unwrap();
/// assert_eq!(r, Resolution::PT15M);
/// assert_eq!(r.to_string(), "PT15M");
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Resolution {
    /// `PTnS`
    Seconds(u32),
    /// `PTnM`
    Minutes(u32),
    /// `PTnH`
    Hours(u32),
    /// `PnD`
    Days(u32),
    /// `PnW`
    Weeks(u32),
    /// `PnM`
    Months(u32),
    /// `PnY`
    Years(u32),
}

impl Resolution {
    /// A quarter hour.
    pub const PT15M: Self = Resolution::Minutes(15);
    /// Half an hour.
    pub const PT30M: Self = Resolution::Minutes(30);
    /// An hour, as the platform writes it.
    pub const PT60M: Self = Resolution::Minutes(60);

    /// The length in seconds, for the units of fixed length.
    fn fixed_seconds(self) -> Option<i64> {
        let (n, unit) = match self {
            Resolution::Seconds(n) => (n, 1),
            Resolution::Minutes(n) => (n, 60),
            Resolution::Hours(n) => (n, 3_600),
            Resolution::Days(n) => (n, DAY),
            Resolution::Weeks(n) => (n, 7 * DAY),
            Resolution::Months(_) | Resolution::Years(_) => return None,
        };
        i64::from(n).checked_mul(unit)
    }

    /// The number of calendar months, for months and years.
    fn months(self) -> Option<i64> {
        match self {
            Resolution::Months(n) => Some(i64::from(n)),
            Resolution::Years(n) => Some(i64::from(n) * 12),
            _ => None,
        }
    }

    /// The number of local calendar days, for days and weeks.
    fn days(self) -> Option<i64> {
        match self {
            Resolution::Days(n) => Some(i64::from(n)),
            Resolution::Weeks(n) => Some(i64::from(n) * 7),
            _ => None,
        }
    }

    /// `from` plus `n` steps, `None` if out of range.
    ///
    /// Seconds, minutes and hours are fixed lengths. Days, weeks, months and years are calendar
    /// steps: when `from` is a local midnight in Western, Central or Eastern European time (with
    /// EU summer time), as the platform's Periods start, they step in that zone's calendar, so a
    /// `P1D` step across a summer time change is 23 or 25 hours; otherwise they step in UTC.
    ///
    /// ```
    /// use entsoe::Resolution;
    /// use entsoe::jiff::Timestamp;
    ///
    /// let oct_1: Timestamp = "2026-09-30T22:00:00Z".parse().unwrap(); // midnight CEST
    /// let nov_1 = Resolution::Months(1).advance(oct_1, 1).unwrap();
    /// assert_eq!(nov_1.to_string(), "2026-10-31T23:00:00Z"); // midnight CET
    /// ```
    pub fn advance(self, from: Timestamp, n: u32) -> Option<Timestamp> {
        if self.fixed_seconds().is_none() || self.days().is_some() {
            if let Some((zone, day)) = european_midnight(from) {
                let target = if let Some(per) = self.days() {
                    let target = day.checked_add(per.checked_mul(i64::from(n))?)?;
                    if target.unsigned_abs() > 8_000_000 {
                        return None;
                    }
                    target
                } else {
                    let months = self.months()?.checked_mul(i64::from(n))?;
                    let (y, m, d) = civil_from_days(day);
                    let index = y.checked_mul(12)?.checked_add(m - 1)?.checked_add(months)?;
                    let (y2, m2) = (index.div_euclid(12), index.rem_euclid(12) + 1);
                    if !(-20_000..=20_000).contains(&y2) {
                        return None;
                    }
                    days_from_civil(y2, m2, d.min(days_in_month(y2, m2)))
                };
                return Timestamp::from_second(local_midnight(target, zone)).ok();
            }
        }
        self.advance_utc(from, n)
    }

    /// `from` plus `n` steps, calendar steps in UTC: how the platform counts a request's longest
    /// period.
    pub(crate) fn advance_utc(self, from: Timestamp, n: u32) -> Option<Timestamp> {
        if let Some(step) = self.fixed_seconds() {
            if step == 0 {
                return None;
            }
            let secs = step.checked_mul(i64::from(n))?;
            return from.checked_add(Span::new().try_seconds(secs).ok()?).ok();
        }
        let months = self.months()?.checked_mul(i64::from(n))?;
        if months == 0 && n != 0 {
            return None;
        }
        let dt = TimeZone::UTC.to_datetime(from);
        let span = Span::new().try_months(months).ok()?;
        TimeZone::UTC.to_timestamp(dt.checked_add(span).ok()?).ok()
    }

    /// The number of positions a Period over `range` has: the whole steps from its start to its
    /// end, or 1 when the range is shorter than one step (the platform publishes, for example, a
    /// year's installed capacity over a one-day interval). `None` if the end falls between two
    /// steps.
    pub fn count(self, range: TimeRange) -> Option<u32> {
        let first = self.advance(range.start, 1)?;
        if first >= range.end {
            return Some(1);
        }
        let estimate: u32 = if let Some(step) = self.fixed_seconds().filter(|_| self.days().is_none()) {
            if step == 0 {
                return None;
            }
            let length = i128::from(range.end.as_second()) - i128::from(range.start.as_second());
            u32::try_from(length / i128::from(step)).ok()?
        } else {
            // Calendar steps: the UTC calendar difference is within one step of the answer.
            let (a, b) = (range.start.as_second(), range.end.as_second());
            let steps = if let Some(per) = self.days() {
                b.checked_sub(a)?.div_euclid(DAY) / per.max(1)
            } else {
                let (ya, ma, _) = civil_from_days(a.div_euclid(DAY));
                let (yb, mb, _) = civil_from_days(b.div_euclid(DAY));
                ((yb - ya) * 12 + mb - ma) / self.months()?.max(1)
            };
            u32::try_from(steps.max(0)).ok()?
        };
        for n in estimate.saturating_sub(2)..=estimate.saturating_add(2) {
            match self.advance(range.start, n) {
                Some(t) if t == range.end => return Some(n),
                Some(t) if t > range.end => return None,
                _ => {}
            }
        }
        None
    }
}

impl FromStr for Resolution {
    type Err = ParseError;
    fn from_str(s: &str) -> Result<Self, ParseError> {
        const E: ParseError = ParseError::new("resolution (PnY, PnM, PnW, PnD, PTnH, PTnM or PTnS)");
        let rest = s.strip_prefix('P').ok_or(E)?;
        let (time, rest) = match rest.strip_prefix('T') {
            Some(r) => (true, r),
            None => (false, rest),
        };
        if rest.len() < 2 || !rest.is_ascii() {
            return Err(E);
        }
        let (digits, unit) = rest.split_at(rest.len() - 1);
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err(E);
        }
        let n: u32 = digits.parse().map_err(|_| E)?;
        if n == 0 {
            return Err(E);
        }
        Ok(match (time, unit) {
            (true, "S") => Resolution::Seconds(n),
            (true, "M") => Resolution::Minutes(n),
            (true, "H") => Resolution::Hours(n),
            (false, "D") => Resolution::Days(n),
            (false, "W") => Resolution::Weeks(n),
            (false, "M") => Resolution::Months(n),
            (false, "Y") => Resolution::Years(n),
            _ => return Err(E),
        })
    }
}

impl fmt::Display for Resolution {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Resolution::Seconds(n) => write!(f, "PT{n}S"),
            Resolution::Minutes(n) => write!(f, "PT{n}M"),
            Resolution::Hours(n) => write!(f, "PT{n}H"),
            Resolution::Days(n) => write!(f, "P{n}D"),
            Resolution::Weeks(n) => write!(f, "P{n}W"),
            Resolution::Months(n) => write!(f, "P{n}M"),
            Resolution::Years(n) => write!(f, "P{n}Y"),
        }
    }
}

#[cfg(feature = "serde")]
impl serde::Serialize for Resolution {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for Resolution {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl serde::de::Visitor<'_> for V {
            type Value = Resolution;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an ISO 8601 duration such as PT15M")
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Resolution, E> {
                v.parse().map_err(E::custom)
            }
        }
        d.deserialize_str(V)
    }
}
