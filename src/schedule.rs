//! The ESS 2.3 `ScheduleMessage` a balancing-group manager sends its TSO: internal trades within
//! one German control area (business type `A02`, process `A17`).
//!
//! ```
//! use entsoe::schedule::{Quantity, ScheduleMessage, TradeSeries, delivery_window};
//! use entsoe::jiff::civil::date;
//! use entsoe::{Eic, Resolution};
//!
//! let day = date(2026, 3, 29); // the clocks go forward: 92 quarter hours
//! let slots = Resolution::PT15M.count(delivery_window(day)?).unwrap_or(0) as usize;
//! assert_eq!(slots, 92);
//!
//! let sender: Eic = "11XSUEDWESTSTRO8".parse()?;
//! let schedule = ScheduleMessage {
//!     id: "SpringTrade".into(),
//!     revision: 1,
//!     sender,
//!     receiver: "10XDE-EON-NETZ-C".parse()?,
//!     area: "10YDE-EON------1".parse()?,
//!     day,
//!     created_at: "2026-03-28T12:00:00Z".parse()?,
//!     series: vec![TradeSeries {
//!         id: "Sale".into(),
//!         revision: 1,
//!         delivering: sender,
//!         receiving: "11XENERGIE2----H".parse()?,
//!         quantities: vec![Quantity::from_kw(3_500_043)?; slots],
//!     }],
//! };
//! assert!(schedule.to_xml()?.contains(r#"<Qty v="3500.043"/>"#));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! Give one quantity per quarter hour of the delivery day, explicit zeros included.
//! `delivering` is the ESS `OutParty` and `receiving` the `InParty`; a reverse flow is its own
//! series, and only one direction may carry power in a quarter hour. Keep the message id across
//! revisions, keep accepted series, and give changed or added series the new message revision.
//! [`ScheduleMessage::to_xml`] checks the whole snapshot before it returns any byte.
//!
//! Every code written must be well formed for its role and carry a valid check character: unlike
//! the reader, which reports a wrong check character, a schedule is the sender's own statement.
//!
//! Sources: the German TSOs' *Prozessbeschreibung Fahrplananmeldung in Deutschland* v4.6, Annex
//! A.2.1, A.5.1–A.5.4 and Table F-1; ETSO's *Scheduling System Implementation Guide* v2r3,
//! §§4.3.1, 4.4.1 and 4.7.2. The output validates against ENTSO-E's ESS 2.3 DTD and XSD.

use crate::{Eic, Resolution, TimeRange};
use core::fmt::{self, Write as _};
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use std::collections::{HashMap, HashSet};
use std::format;
use std::string::String;
use std::vec::Vec;

/// One ESS 2.3 schedule of internal trades within a single control area.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ScheduleMessage {
    /// The sender's id, the same for every revision of this schedule: 1–35 ASCII letters or digits.
    pub id: String,
    /// The message revision, 1–999.
    pub revision: u16,
    /// The nominating balancing group (a party code, `..X…`).
    pub sender: Eic,
    /// The receiving TSO (a party code, `10X…`).
    pub receiver: Eic,
    /// The TSO's control area (an area code, `10Y…`).
    pub area: Eic,
    /// The delivery day (CET/CEST).
    pub day: Date,
    /// When the message was prepared; written in UTC to whole seconds.
    pub created_at: Timestamp,
    /// Every directional trade of this nomination, in the order written.
    pub series: Vec<TradeSeries>,
}

/// The delivery from one balancing group to another within the area, per quarter hour.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TradeSeries {
    /// The sender's series id: 1–35 ASCII letters or digits, unique in the message.
    pub id: String,
    /// The message revision in which the series last changed.
    pub revision: u16,
    /// The delivering balancing group, the ESS `OutParty`.
    pub delivering: Eic,
    /// The receiving balancing group, the ESS `InParty`.
    pub receiving: Eic,
    /// One quantity per quarter hour from the start of the delivery day, in order.
    pub quantities: Vec<Quantity>,
}

/// A quarter-hour quantity in whole kilowatts, written in megawatts with the shortest exact
/// decimal (`3500.043`, `0.1`, `12`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct Quantity(u64);

impl Quantity {
    /// Zero.
    pub const ZERO: Quantity = Quantity(0);

    /// A quantity of `kw` kilowatts; refused when its megawatt text would exceed the 17
    /// characters of the ESS field.
    pub fn from_kw(kw: u64) -> Result<Self, ScheduleError> {
        let q = Quantity(kw);
        let (_, places) = q.fraction();
        let whole_digits = (kw / 1000).checked_ilog10().map_or(1, |d| d as usize + 1);
        let width = whole_digits.saturating_add(places).saturating_add(usize::from(places != 0));
        if width > 17 {
            return Err(ScheduleError::QuantityTooLong(kw));
        }
        Ok(q)
    }

    /// The quantity in kilowatts.
    pub fn kw(self) -> u64 {
        self.0
    }

    fn fraction(self) -> (u64, usize) {
        match self.0 % 1000 {
            0 => (0, 0),
            n if n % 100 == 0 => (n / 100, 1),
            n if n % 10 == 0 => (n / 10, 2),
            n => (n, 3),
        }
    }
}

impl fmt::Display for Quantity {
    /// Megawatts: `3500.043`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0 / 1000)?;
        match self.fraction() {
            (_, 0) => Ok(()),
            (part, places) => write!(f, ".{part:0places$}"),
        }
    }
}

/// Why a schedule cannot be written.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum ScheduleError {
    /// The quantity's megawatt text is longer than the 17 characters of the ESS field.
    QuantityTooLong(u64),
    /// A message or series id is not 1–35 ASCII letters or digits.
    InvalidId(&'static str),
    /// A revision lies outside `1..=maximum`.
    InvalidRevision {
        /// The field.
        field: &'static str,
        /// The highest allowed value.
        maximum: u16,
        /// The value given.
        value: u16,
    },
    /// A code is not of the kind its role needs, or its check character is wrong.
    WrongCode {
        /// The role: sender, receiver, area, delivering, receiving.
        role: &'static str,
        /// The code given.
        code: Eic,
        /// What the role needs.
        expected: &'static str,
    },
    /// A time cannot be written in the ESS UTC form.
    InvalidTime(&'static str),
    /// The delivery day starts outside UTC years 2000–2099, the range qualified against the
    /// ESS core schema.
    DayOutsideSchemaRange(Date),
    /// A nomination needs at least one series.
    EmptySchedule,
    /// A series id appears twice.
    DuplicateId(String),
    /// A series does not involve the sender, or connects a balancing group to itself.
    InvalidParties(String),
    /// Two series describe the same direction between the same two balancing groups.
    DuplicateTrade(String),
    /// A series does not have one quantity per quarter hour of the day.
    IntervalCount {
        /// The series id.
        id: String,
        /// The quarter hours of the delivery day.
        expected: usize,
        /// The quantities given.
        actual: usize,
    },
    /// A series and its reverse both deliver in the same quarter hour.
    OverlappingFlows {
        /// The id of the second direction.
        id: String,
        /// The quarter hour, from 1.
        position: usize,
    },
}

impl fmt::Display for ScheduleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::QuantityTooLong(kw) => write!(f, "{kw} kW exceeds the ESS quantity field width"),
            Self::InvalidId(field) => write!(f, "{field} must contain 1 to 35 ASCII letters or digits"),
            Self::InvalidRevision { field, maximum, value } => {
                write!(f, "{field} must be between 1 and {maximum}, got {value}")
            }
            Self::WrongCode { role, code, expected } => write!(f, "{role} {code}: expected {expected}"),
            Self::InvalidTime(what) => write!(f, "{what} cannot be represented in the ESS UTC format"),
            Self::DayOutsideSchemaRange(day) => {
                write!(f, "delivery day {day}: the interval must start in UTC year 2000 through 2099")
            }
            Self::EmptySchedule => f.write_str("the nomination needs at least one trade series"),
            Self::DuplicateId(id) => write!(f, "duplicate series ID {id}"),
            Self::InvalidParties(id) => {
                write!(f, "series {id} must connect the sender and a different balancing group")
            }
            Self::DuplicateTrade(id) => write!(f, "series {id} repeats a directional trade"),
            Self::IntervalCount { id, expected, actual } => {
                write!(f, "series {id} needs {expected} quarter-hours, got {actual}")
            }
            Self::OverlappingFlows { id, position } => {
                write!(f, "series {id} and its reverse both deliver at position {position}")
            }
        }
    }
}

impl std::error::Error for ScheduleError {}

/// The delivery day in UTC, `[start, end)`: 23, 24 or 25 hours. Days starting outside UTC years
/// 2000–2099 are refused, the range qualified against the ESS core schema.
pub fn delivery_window(day: Date) -> Result<TimeRange, ScheduleError> {
    // Bound the day before computing with it; the UTC start is checked below.
    if !(1999..=2100).contains(&day.year()) {
        return Err(ScheduleError::DayOutsideSchemaRange(day));
    }
    let window = TimeRange::market_day(day);
    if !(2000..=2099).contains(&TimeZone::UTC.to_datetime(window.start()).year()) {
        return Err(ScheduleError::DayOutsideSchemaRange(day));
    }
    Ok(window)
}

impl ScheduleMessage {
    /// The ESS 2.3 XML of this schedule, after every check; a refusal returns no XML.
    pub fn to_xml(&self) -> Result<String, ScheduleError> {
        let window = delivery_window(self.day)?;
        check_id("message ID", &self.id)?;
        check_revision("message revision", self.revision, 999)?;
        check_code("sender", self.sender, Kind::Party)?;
        check_code("receiver", self.receiver, Kind::Tso)?;
        check_code("area", self.area, Kind::ControlArea)?;
        let positions = Resolution::PT15M.count(window).ok_or(ScheduleError::InvalidTime("delivery day"))?;
        self.check_series(positions as usize)?;
        let interval = format!("{}/{}", Minute(window.start()), Minute(window.end()));
        let created_at = created(self.created_at)?;

        // Every interpolated text is a checked id, an EIC, a number or a generated UTC time.
        let mut xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<ScheduleMessage DtdVersion="2" DtdRelease="3">
<MessageIdentification v="{}"/><MessageVersion v="{}"/>
<MessageType v="A01"/><ProcessType v="A17"/><ScheduleClassificationType v="A01"/>
<SenderIdentification v="{}" codingScheme="A01"/><SenderRole v="A08"/>
<ReceiverIdentification v="{}" codingScheme="A01"/><ReceiverRole v="A04"/>
<MessageDateTime v="{created_at}"/><ScheduleTimeInterval v="{interval}"/>
"#,
            self.id, self.revision, self.sender, self.receiver
        );
        for s in &self.series {
            s.write_xml(&mut xml, self.area, &interval);
        }
        xml.push_str("</ScheduleMessage>\n");
        Ok(xml)
    }

    fn check_series(&self, positions: usize) -> Result<(), ScheduleError> {
        if self.series.is_empty() {
            return Err(ScheduleError::EmptySchedule);
        }
        let mut ids = HashSet::new();
        let mut trades: HashMap<(Eic, Eic), &[Quantity]> = HashMap::new();
        for s in &self.series {
            check_id("series ID", &s.id)?;
            check_revision("series revision", s.revision, self.revision)?;
            if !ids.insert(s.id.as_str()) {
                return Err(ScheduleError::DuplicateId(s.id.clone()));
            }
            check_code("delivering", s.delivering, Kind::Party)?;
            check_code("receiving", s.receiving, Kind::Party)?;
            if s.delivering == s.receiving || (s.delivering != self.sender && s.receiving != self.sender) {
                return Err(ScheduleError::InvalidParties(s.id.clone()));
            }
            if s.quantities.len() != positions {
                return Err(ScheduleError::IntervalCount {
                    id: s.id.clone(),
                    expected: positions,
                    actual: s.quantities.len(),
                });
            }
            if trades.insert((s.delivering, s.receiving), &s.quantities).is_some() {
                return Err(ScheduleError::DuplicateTrade(s.id.clone()));
            }
            let reverse = trades.get(&(s.receiving, s.delivering));
            let both =
                reverse.and_then(|r| s.quantities.iter().zip(r.iter()).position(|(a, b)| a.0 > 0 && b.0 > 0));
            if let Some(i) = both {
                return Err(ScheduleError::OverlappingFlows {
                    id: s.id.clone(),
                    position: i.saturating_add(1),
                });
            }
        }
        Ok(())
    }
}

impl TradeSeries {
    fn write_xml(&self, xml: &mut String, area: Eic, interval: &str) {
        let _ = write!(
            xml,
            r#"<ScheduleTimeSeries>
<SendersTimeSeriesIdentification v="{}"/><SendersTimeSeriesVersion v="{}"/>
<BusinessType v="A02"/><Product v="8716867000016"/><ObjectAggregation v="A01"/>
<InArea v="{area}" codingScheme="A01"/><OutArea v="{area}" codingScheme="A01"/>
<InParty v="{}" codingScheme="A01"/><OutParty v="{}" codingScheme="A01"/>
<MeasurementUnit v="MAW"/><Period><TimeInterval v="{interval}"/><Resolution v="PT15M"/>
"#,
            self.id, self.revision, self.receiving, self.delivering
        );
        for (pos, qty) in (1u32..).zip(&self.quantities) {
            let _ = writeln!(xml, r#"<Interval><Pos v="{pos}"/><Qty v="{qty}"/></Interval>"#);
        }
        xml.push_str("</Period></ScheduleTimeSeries>\n");
    }
}

#[derive(Clone, Copy)]
enum Kind {
    /// Any party code: the third character is `X`.
    Party,
    /// A TSO's party code: `10X`.
    Tso,
    /// A control area: `10Y`.
    ControlArea,
}

fn check_code(role: &'static str, code: Eic, kind: Kind) -> Result<(), ScheduleError> {
    let s = code.as_str();
    let (ok, expected) = match kind {
        Kind::Party => (s.get(2..3) == Some("X"), "a party code (..X…) with a valid check character"),
        Kind::Tso => (s.starts_with("10X"), "a TSO party code (10X…) with a valid check character"),
        Kind::ControlArea => {
            (s.starts_with("10Y"), "a control-area code (10Y…) with a valid check character")
        }
    };
    if ok && code.has_valid_check_char() {
        Ok(())
    } else {
        Err(ScheduleError::WrongCode { role, code, expected })
    }
}

fn check_id(field: &'static str, value: &str) -> Result<(), ScheduleError> {
    if !(1..=35).contains(&value.len()) || !value.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(ScheduleError::InvalidId(field));
    }
    Ok(())
}

fn check_revision(field: &'static str, value: u16, maximum: u16) -> Result<(), ScheduleError> {
    if !(1..=maximum).contains(&value) {
        return Err(ScheduleError::InvalidRevision { field, maximum, value });
    }
    Ok(())
}

/// `2026-03-28T23:00Z`.
struct Minute(Timestamp);

impl fmt::Display for Minute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let t = TimeZone::UTC.to_datetime(self.0);
        write!(f, "{:04}-{:02}-{:02}T{:02}:{:02}Z", t.year(), t.month(), t.day(), t.hour(), t.minute())
    }
}

/// `2026-03-28T12:00:00Z`, whole seconds, years 1–9999.
fn created(t: Timestamp) -> Result<String, ScheduleError> {
    let t = TimeZone::UTC.to_datetime(t);
    if t.year() < 1 {
        return Err(ScheduleError::InvalidTime("message timestamp"));
    }
    Ok(format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        t.year(),
        t.month(),
        t.day(),
        t.hour(),
        t.minute(),
        t.second()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::string::ToString;

    #[test]
    fn megawatts_preserve_every_kilowatt_within_the_wire_width() {
        for (kw, expected) in [
            (0, "0"),
            (1, "0.001"),
            (10, "0.01"),
            (100, "0.1"),
            (999, "0.999"),
            (1000, "1"),
            (3_500_043, "3500.043"),
            (9_999_999_999_999_999, "9999999999999.999"),
            (18_446_744_073_709_551_000, "18446744073709551"),
        ] {
            assert_eq!(Quantity::from_kw(kw).unwrap().to_string(), expected);
        }
        for kw in [10_000_000_000_000_001, u64::MAX] {
            assert_eq!(Quantity::from_kw(kw), Err(ScheduleError::QuantityTooLong(kw)));
        }
    }
}
