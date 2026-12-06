//! Series, Periods and points.

use super::document::{code, eic, number, time};
use super::{Document, Ev, Events, MAX_POSITION, Tag};
use crate::{
    AuctionType, BusinessType, ContractType, Currency, CurveType, Decimal, Eic, Error, ObjectAggregation,
    PsrType, Resolution, TimeRange, UnitOfMeasure,
};
use core::fmt;
use jiff::Timestamp;
use std::boxed::Box;
use std::io::BufRead;
use std::string::String;
use std::vec::Vec;

/// One time series as published, with its identity and its Periods.
///
/// Two series of one answer differ in at least one identity field (business type, domains,
/// contract type, auction type, sequence, production type, resource, …); nothing is merged.
#[derive(Clone, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub struct Series {
    /// The series' identifier within its document (`1`, `2`, …).
    pub mrid: Box<str>,
    /// What the series holds, such as `A62` (spot price) or `A01` (production).
    pub business_type: BusinessType,
    /// How points cover their Period: `A01` (every position) or `A03` (a point holds until the
    /// next one).
    pub curve_type: CurveType,
    /// The unit: a price per unit, or a quantity's unit.
    pub measure: Option<Measure>,
    /// `in_Domain` or `inBiddingZone_Domain`.
    pub in_domain: Option<Eic>,
    /// `out_Domain` or `outBiddingZone_Domain`.
    pub out_domain: Option<Eic>,
    /// The market agreement, such as `A01` (day-ahead).
    pub contract_type: Option<ContractType>,
    /// The auction type.
    pub auction_type: Option<AuctionType>,
    /// The classification sequence: for prices in DE_LU and AT, 1 is the day-ahead coupling and
    /// 2 the second auction.
    pub sequence: Option<u32>,
    /// The production type, such as `B16` (solar).
    pub psr_type: Option<PsrType>,
    /// How the series is aggregated, such as `A08` (resource type).
    pub object_aggregation: Option<ObjectAggregation>,
    /// The registered resource (a production unit), for unit-level data.
    pub resource: Option<Box<str>>,
    /// The power system resource (a generation unit) inside `MktPSRType`.
    pub unit: Option<Box<str>>,
    /// The resource's or unit's name.
    pub unit_name: Option<Box<str>>,
    /// When the series was last updated, if the platform says.
    pub updated: Option<Timestamp>,
    /// The Periods, in order and not overlapping. A gap between two is not filled.
    pub periods: Vec<Period>,
    #[cfg_attr(feature = "serde", serde(skip))]
    generation_load: bool,
}

/// The direction of a generation or load series.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub enum Flow {
    /// Into the area: generation (`inBiddingZone_Domain`).
    Generation,
    /// Out of the area: consumption, such as pumping or load (`outBiddingZone_Domain`).
    Consumption,
}

/// The unit of a series' values.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub enum Measure {
    /// A price: currency per unit, such as EUR/MWH.
    Price {
        /// The currency.
        currency: Currency,
        /// The unit priced.
        unit: UnitOfMeasure,
    },
    /// A quantity, such as MAW (megawatt).
    Quantity {
        /// The unit.
        unit: UnitOfMeasure,
    },
}

impl fmt::Display for Measure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Measure::Price { currency, unit } => write!(f, "{currency}/{unit}"),
            Measure::Quantity { unit } => write!(f, "{unit}"),
        }
    }
}

/// One value over one interval.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Point {
    /// The first instant.
    pub start: Timestamp,
    /// The instant after the last.
    pub end: Timestamp,
    /// The value as published: the quantity, or for a price series the price.
    pub value: Decimal,
    /// The price of a point that has a quantity as well (capacity allocations publish both).
    pub price: Option<Decimal>,
}

/// A Period of a series: an interval, a resolution and the points as published.
///
/// [`points`](Self::points) yields one [`Point`] per position: every published one, and for an
/// `A03` curve the positions a published point covers until the next. After
/// [`Series::clip`] only the positions starting in the clipped range are yielded, with values
/// that began before it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Period {
    start: Timestamp,
    end: Timestamp,
    resolution: Resolution,
    /// Positions of the published interval.
    count: u32,
    /// Published (position, value), positions strictly increasing.
    published: Vec<(u32, Decimal)>,
    /// Published prices of points that also have a quantity, by position. Usually empty.
    prices: Vec<(u32, Decimal)>,
    /// The positions kept, inclusive.
    first: u32,
    last: u32,
    fill: bool,
}

impl Period {
    /// The interval of the positions this Period yields.
    pub fn interval(&self) -> TimeRange {
        let start = self.position_start(self.first).unwrap_or(self.start);
        let end = self.position_end(self.last);
        TimeRange::exact(start, end).unwrap_or(TimeRange::exact(self.start, self.end).unwrap_or_else(|| {
            // A Period always has start < end; this is unreachable.
            TimeRange::market_day(jiff::civil::date(1970, 1, 1))
        }))
    }

    /// The interval as published, before any clipping.
    pub fn published_interval(&self) -> TimeRange {
        TimeRange::exact(self.start, self.end).unwrap_or_else(|| self.interval())
    }

    /// The length of one position.
    pub fn resolution(&self) -> Resolution {
        self.resolution
    }

    /// The (position, value) pairs as published, before filling.
    pub fn published(&self) -> &[(u32, Decimal)] {
        &self.published
    }

    /// The points, one per position, `A03` filled.
    pub fn points(&self) -> Points<'_> {
        let index = self.published.partition_point(|&(p, _)| p <= self.first);
        Points { period: self, position: self.first, index }
    }

    fn position_start(&self, position: u32) -> Option<Timestamp> {
        self.resolution.advance(self.start, position.checked_sub(1)?)
    }

    fn position_end(&self, position: u32) -> Timestamp {
        self.resolution.advance(self.start, position).map_or(self.end, |t| t.min(self.end))
    }

    /// Keep the positions whose start lies in `range`. `None` if none does.
    fn clip(mut self, range: TimeRange) -> Option<Period> {
        let starts_before = |p: u32, t: Timestamp| self.position_start(p).is_none_or(|s| s < t);
        // The first position starting at or after range.start.
        let (mut lo, mut hi) = (self.first, self.last.saturating_add(1));
        while lo < hi {
            let mid = lo.saturating_add(hi.saturating_sub(lo) / 2);
            if starts_before(mid, range.start()) { lo = mid.saturating_add(1) } else { hi = mid }
        }
        let first = lo;
        // The first position starting at or after range.end.
        let (mut lo, mut hi) = (first, self.last.saturating_add(1));
        while lo < hi {
            let mid = lo.saturating_add(hi.saturating_sub(lo) / 2);
            if starts_before(mid, range.end()) { lo = mid.saturating_add(1) } else { hi = mid }
        }
        let last = lo.checked_sub(1)?;
        if first > last {
            return None;
        }
        self.first = first;
        self.last = last;
        // Points before the window matter only for the value at the window's start (A03).
        let keep_from = self.published.partition_point(|&(p, _)| p <= first).saturating_sub(1);
        let keep_to = self.published.partition_point(|&(p, _)| p <= last);
        self.published.truncate(keep_to);
        self.published.drain(..keep_from.min(self.published.len()));
        let from = self.published.first().map_or(first, |&(p, _)| p);
        self.prices.retain(|&(p, _)| from <= p && p <= last);
        self.points().next()?;
        Some(self)
    }
}

#[cfg(feature = "serde")]
impl serde::Serialize for Period {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        struct P<'a>(&'a Period);
        impl serde::Serialize for P<'_> {
            fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.collect_seq(self.0.points())
            }
        }
        let mut st = s.serialize_struct("Period", 3)?;
        st.serialize_field("interval", &self.interval())?;
        st.serialize_field("resolution", &self.resolution)?;
        st.serialize_field("points", &P(self))?;
        st.end()
    }
}

/// The points of a [`Period`].
#[derive(Clone, Debug)]
pub struct Points<'a> {
    period: &'a Period,
    position: u32,
    /// The index of the first published point after `position`.
    index: usize,
}

impl Iterator for Points<'_> {
    type Item = Point;

    fn next(&mut self) -> Option<Point> {
        let p = self.period;
        loop {
            if self.position > p.last || self.position == 0 {
                return None;
            }
            let position = self.position;
            self.position = self.position.checked_add(1).unwrap_or(0);
            while p.published.get(self.index).is_some_and(|&(q, _)| q <= position) {
                self.index = self.index.saturating_add(1);
            }
            let value = match self.index.checked_sub(1).and_then(|i| p.published.get(i)) {
                Some(&(q, v)) if q == position || (p.fill && q < position) => v,
                _ => continue,
            };
            let start = p.position_start(position)?;
            let price = if p.prices.is_empty() {
                None
            } else {
                let i = p.prices.partition_point(|&(q, _)| q <= position);
                i.checked_sub(1)
                    .and_then(|i| p.prices.get(i))
                    .filter(|&&(q, _)| q == position || p.fill)
                    .map(|&(_, v)| v)
            };
            return Some(Point { start, end: p.position_end(position), value, price });
        }
    }
}

impl Series {
    /// Every point of every Period, in order.
    pub fn points(&self) -> impl Iterator<Item = Point> + '_ {
        self.periods.iter().flat_map(Period::points)
    }

    /// For generation and load documents: generation (into the area) or consumption (out of it).
    pub fn flow(&self) -> Option<Flow> {
        if !self.generation_load {
            return None;
        }
        match (self.in_domain, self.out_domain) {
            (Some(_), None) => Some(Flow::Generation),
            (None, Some(_)) => Some(Flow::Consumption),
            _ => None,
        }
    }

    /// The resolution, when every Period has the same.
    pub fn resolution(&self) -> Option<Resolution> {
        let first = self.periods.first()?.resolution;
        self.periods.iter().all(|p| p.resolution == first).then_some(first)
    }

    /// The intervals between consecutive Periods that no Period covers.
    pub fn gaps(&self) -> impl Iterator<Item = TimeRange> + '_ {
        self.periods.windows(2).filter_map(|w| match w {
            [a, b] => TimeRange::exact(a.interval().end(), b.interval().start()),
            _ => None,
        })
    }

    /// The series with only the points that start in `range`; `None` if none does.
    pub fn clip(mut self, range: TimeRange) -> Option<Series> {
        self.periods = core::mem::take(&mut self.periods).into_iter().filter_map(|p| p.clip(range)).collect();
        (!self.periods.is_empty()).then_some(self)
    }

    /// The fields that tell two series of one data item apart.
    #[cfg(feature = "client")]
    pub(crate) fn key(&self) -> Key {
        Key {
            business_type: self.business_type,
            in_domain: self.in_domain,
            out_domain: self.out_domain,
            contract_type: self.contract_type,
            auction_type: self.auction_type,
            sequence: self.sequence,
            psr_type: self.psr_type,
            object_aggregation: self.object_aggregation,
            resource: self.resource.clone(),
            unit: self.unit.clone(),
            measure: self.measure,
            curve_type: self.curve_type,
            resolution: self.resolution(),
        }
    }

    /// Append the Periods of the same series' next piece.
    #[cfg(feature = "client")]
    pub(crate) fn append(&mut self, next: Series) {
        self.periods.extend(next.periods);
        if next.updated > self.updated {
            self.updated = next.updated;
        }
    }
}

#[cfg(feature = "client")]
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(crate) struct Key {
    business_type: BusinessType,
    in_domain: Option<Eic>,
    out_domain: Option<Eic>,
    contract_type: Option<ContractType>,
    auction_type: Option<AuctionType>,
    sequence: Option<u32>,
    psr_type: Option<PsrType>,
    object_aggregation: Option<ObjectAggregation>,
    resource: Option<Box<str>>,
    unit: Option<Box<str>>,
    measure: Option<Measure>,
    curve_type: CurveType,
    resolution: Option<Resolution>,
}

/// A Period while it is read.
#[derive(Default)]
struct RawPeriod {
    start: Option<Timestamp>,
    end: Option<Timestamp>,
    resolution: Option<Resolution>,
    published: Vec<(u32, Decimal)>,
    prices: Vec<(u32, Decimal)>,
}

/// A Point while it is read.
#[derive(Default)]
struct RawPoint {
    position: Option<u32>,
    quantity: Option<Decimal>,
    price: Option<Decimal>,
}

/// Read one `TimeSeries`; the reader is just past its start tag.
pub(crate) fn read<R: BufRead>(
    events: &mut Events<R>,
    index: usize,
    document: &Document,
    points: &mut u64,
) -> Result<Series, Error> {
    let at = |e: Error| match e {
        Error::Document { series: None, period, position, reason } => {
            Error::Document { series: Some(index), period, position, reason }
        }
        Error::Limit { limit, series: None } => Error::Limit { limit, series: Some(index) },
        e => e,
    };
    read_series(events, document, points).map_err(at)
}

fn read_series<R: BufRead>(
    events: &mut Events<R>,
    document: &Document,
    points: &mut u64,
) -> Result<Series, Error> {
    let mut mrid = String::new();
    let mut business_type = None;
    let mut curve_type = None;
    let mut currency = None;
    let mut price_unit = None;
    let mut quantity_unit = None;
    let mut s = Series {
        mrid: Box::default(),
        business_type: BusinessType::Other(crate::Code::known("A00")),
        curve_type: CurveType::SequentialFixedSizeBlock,
        measure: None,
        in_domain: None,
        out_domain: None,
        contract_type: None,
        auction_type: None,
        sequence: None,
        psr_type: None,
        object_aggregation: None,
        resource: None,
        unit: None,
        unit_name: None,
        updated: None,
        periods: Vec::new(),
        generation_load: document.generation_load,
    };
    let mut period: Option<RawPeriod> = None;
    let mut point: Option<RawPoint> = None;
    let mut raw_periods: Vec<RawPeriod> = Vec::new();
    loop {
        match events.next()? {
            Ev::Start(tag) => match (events.depth, tag) {
                (3, Tag::Period) => period = Some(RawPeriod::default()),
                (4, Tag::Point) if period.is_some() => point = Some(RawPoint::default()),
                (3, Tag::MktPsrType) | (4, Tag::PowerSystemResources) => {}
                (4, Tag::TimeInterval) if period.is_some() => {}
                (_, Tag::Other) => events.skip()?,
                _ => {}
            },
            Ev::End(tag) => {
                let depth = events.depth;
                let parent = events.parent(0);
                let text = events.take_text();
                match (depth, tag) {
                    (1, Tag::TimeSeries) => break,
                    (2, Tag::MRid) => mrid = text,
                    (2, Tag::BusinessType) => business_type = Some(code(&text, "businessType")?),
                    (2, Tag::CurveType) => curve_type = Some(code::<CurveType>(&text, "curveType")?),
                    (2, Tag::ObjectAggregation) => {
                        s.object_aggregation = Some(code(&text, "objectAggregation")?)
                    }
                    (2, Tag::InDomain) => s.in_domain = Some(eic(&text, "in domain")?),
                    (2, Tag::OutDomain) => s.out_domain = Some(eic(&text, "out domain")?),
                    (2, Tag::ContractType) => {
                        s.contract_type = Some(code(&text, "contract_MarketAgreement.type")?);
                    }
                    (2, Tag::AuctionType) => s.auction_type = Some(code(&text, "auction.type")?),
                    (2, Tag::Currency) => currency = Some(code::<Currency>(&text, "currency_Unit.name")?),
                    (2, Tag::PriceUnit) => {
                        price_unit = Some(code::<UnitOfMeasure>(&text, "price_Measure_Unit.name")?)
                    }
                    (2, Tag::QuantityUnit) => {
                        quantity_unit = Some(code::<UnitOfMeasure>(&text, "quantity_Measure_Unit.name")?);
                    }
                    (2, Tag::Sequence) => {
                        s.sequence = Some(number(
                            &text,
                            "classificationSequence_AttributeInstanceComponent.position",
                        )?);
                    }
                    (2, Tag::RegisteredResource) => s.resource = Some(text.into_boxed_str()),
                    (2, Tag::RegisteredResourceName) => s.unit_name = Some(text.into_boxed_str()),
                    (2, Tag::Updated) => s.updated = Some(time(&text, "update_DateAndOrTime.dateTime")?),
                    (3, Tag::PsrType) => s.psr_type = Some(code(&text, "psrType")?),
                    (4, Tag::MRid) if parent == Some(Tag::PowerSystemResources) => {
                        s.unit = Some(text.into_boxed_str());
                    }
                    (4, Tag::Name) if parent == Some(Tag::PowerSystemResources) => {
                        s.unit_name = Some(text.into_boxed_str());
                    }
                    (4, Tag::Start) if parent == Some(Tag::TimeInterval) => {
                        if let Some(p) = period.as_mut() {
                            p.start = Some(time(&text, "Period start")?);
                        }
                    }
                    (4, Tag::End) if parent == Some(Tag::TimeInterval) => {
                        if let Some(p) = period.as_mut() {
                            p.end = Some(time(&text, "Period end")?);
                        }
                    }
                    (3, Tag::Resolution) => {
                        if let Some(p) = period.as_mut() {
                            p.resolution = Some(text.parse().map_err(|_| {
                                Error::document(std::format!(
                                    "resolution {} is not a duration of one unit",
                                    crate::error::escape_quoted(text.as_bytes())
                                ))
                            })?);
                        }
                    }
                    (4, Tag::Position) => {
                        if let Some(pt) = point.as_mut() {
                            pt.position = Some(number(&text, "position")?);
                        }
                    }
                    (4, tag @ (Tag::PriceAmount | Tag::Quantity)) => {
                        if let Some(pt) = point.as_mut() {
                            let slot = if tag == Tag::Quantity { &mut pt.quantity } else { &mut pt.price };
                            if slot.is_some() {
                                return Err(Error::document("a Point with a repeated value"));
                            }
                            *slot = Some(
                                decimal(&text)
                                    .ok_or_else(|| Error::document("a value that is not a decimal"))?,
                            );
                        }
                    }
                    (3, Tag::Point) => {
                        let (Some(pt), Some(p)) = (point.take(), period.as_mut()) else { continue };
                        let index = raw_periods.len();
                        let ctx = |position: Option<u32>, reason: &str| Error::Document {
                            series: None,
                            period: Some(index),
                            position,
                            reason: reason.into(),
                        };
                        let position = pt.position.ok_or_else(|| ctx(None, "a Point without a position"))?;
                        let (value, price) = match (pt.quantity, pt.price) {
                            (Some(q), price) => (q, price),
                            (None, Some(price)) => (price, None),
                            (None, None) => return Err(ctx(Some(position), "a Point without a value")),
                        };
                        if position == 0 || position > MAX_POSITION {
                            return Err(ctx(Some(position), "position out of range"));
                        }
                        match p.published.last() {
                            Some(&(last, _)) if last == position => {
                                return Err(ctx(Some(position), "repeated position"));
                            }
                            Some(&(last, _)) if last > position => {
                                return Err(ctx(Some(position), "position goes backwards"));
                            }
                            _ => {}
                        }
                        p.published.push((position, value));
                        if let Some(price) = price {
                            p.prices.push((position, price));
                        }
                    }
                    (2, Tag::Period) => {
                        if let Some(p) = period.take() {
                            raw_periods.push(p);
                        }
                    }
                    _ => {}
                }
            }
            Ev::Eof => return Err(Error::document("the document ends inside a TimeSeries")),
        }
    }
    s.mrid = mrid.into_boxed_str();
    s.business_type = business_type.ok_or_else(|| Error::document("a TimeSeries without businessType"))?;
    // The XSD makes curveType optional; A01 is the default.
    s.curve_type = curve_type.unwrap_or(CurveType::SequentialFixedSizeBlock);
    let fill = match s.curve_type {
        CurveType::SequentialFixedSizeBlock => false,
        CurveType::VariableSizedBlock => true,
        other => return Err(Error::document(std::format!("curve type {other} is not read by this version"))),
    };
    s.measure = match (currency, price_unit, quantity_unit) {
        (Some(currency), Some(unit), _) => Some(Measure::Price { currency, unit }),
        (_, _, Some(unit)) => Some(Measure::Quantity { unit }),
        _ => None,
    };
    // Generation documents carry the area as either the in or the out domain (the flow).
    if matches!(document.document_type.code().as_str(), "A73" | "A74" | "A75")
        && s.in_domain.is_some() == s.out_domain.is_some()
    {
        return Err(Error::document(
            "a generation series needs exactly one of inBiddingZone_Domain and outBiddingZone_Domain",
        ));
    }
    for (index, raw) in raw_periods.into_iter().enumerate() {
        let period = finish_period(raw, fill).map_err(|e| match e {
            Error::Document { series, period: None, position, reason } => {
                Error::Document { series, period: Some(index), position, reason }
            }
            e => e,
        })?;
        *points = points.saturating_add(u64::from(period.count));
        if *points > events.limits.max_points {
            return Err(Error::Limit { limit: "max_points", series: None });
        }
        if let Some(prev) = s.periods.last() {
            if prev.end > period.start {
                return Err(Error::Document {
                    series: None,
                    period: Some(index),
                    position: None,
                    reason: "Periods overlap or are out of order".into(),
                });
            }
        }
        s.periods.push(period);
    }
    if s.periods.is_empty() {
        return Err(Error::document("a TimeSeries without a Period"));
    }
    Ok(s)
}

fn finish_period(raw: RawPeriod, fill: bool) -> Result<Period, Error> {
    let start = raw.start.ok_or_else(|| Error::document("a Period without a start"))?;
    let end = raw.end.ok_or_else(|| Error::document("a Period without an end"))?;
    let resolution = raw.resolution.ok_or_else(|| Error::document("a Period without a resolution"))?;
    let interval =
        TimeRange::exact(start, end).ok_or_else(|| Error::document("a Period that ends before it starts"))?;
    let count = resolution.count(interval).ok_or_else(|| {
        Error::document("the Period's end is not a whole number of resolutions from its start")
    })?;
    if count > MAX_POSITION {
        return Err(Error::Limit { limit: "positions", series: None });
    }
    if let Some(&(last, _)) = raw.published.last() {
        if last > count {
            return Err(Error::Document {
                series: None,
                period: None,
                position: Some(last),
                reason: std::format!("position beyond the Period's {count} positions"),
            });
        }
    }
    if !fill && raw.published.len() != count as usize {
        let missing = (1..=count).zip(raw.published.iter()).find(|(i, (p, _))| i != p).map_or_else(
            || u32::try_from(raw.published.len()).map_or(count, |n| n.saturating_add(1)),
            |(i, _)| i,
        );
        return Err(Error::Document {
            series: None,
            period: None,
            position: Some(missing),
            reason: "a gap in an A01 curve (every position must be published)".into(),
        });
    }
    Ok(Period {
        start,
        end,
        resolution,
        count,
        published: raw.published,
        prices: raw.prices,
        first: 1,
        last: count,
        fill,
    })
}

/// An XSD decimal: an optional sign, digits, an optional point and digits. No exponent.
fn decimal(text: &str) -> Option<Decimal> {
    let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
    let (int, frac) = digits.split_once('.').unwrap_or((digits, ""));
    let plain = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if (int.is_empty() && frac.is_empty()) || !plain(int) || !plain(frac) {
        return None;
    }
    text.parse().ok()
}
