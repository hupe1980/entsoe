//! The reader: answers of the platform as series, streaming and bounded.
//!
//! ```
//! use entsoe::xml::{self, Response};
//!
//! let bytes = std::fs::read("tests/fixtures/guide/12.1.D_Energy_Prices.xml")?;
//! match xml::read(bytes.as_slice())? {
//!     Response::Series(reader) => {
//!         for series in reader {
//!             let series = series?;
//!             println!("{:?} {} points", series.sequence, series.points().count());
//!         }
//!     }
//!     Response::NoData(_) => println!("no data"),
//!     Response::Refused(ack) => println!("refused: {}", ack.text),
//! }
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! The reader takes any [`BufRead`]. It holds one series at a time, counts the bytes it reads,
//! refuses `DOCTYPE` and entity declarations, and checks every Period before yielding it; see
//! [`Limits`].

mod ack;
mod document;
mod series;

pub use ack::{Acknowledgement, Refusal};
pub use document::Document;
#[cfg(feature = "client")]
pub(crate) use series::Key;
pub use series::{Flow, Measure, Period, Point, Points, Series};

use crate::Error;
use crate::error::escape_quoted;
use quick_xml::events::Event;
use std::io::BufRead;
use std::string::String;
use std::vec::Vec;

/// Bounds on what one document may cost. The defaults fit every answer the platform gives.
///
/// Fixed, not configurable: a text node of at most 4 KiB, nesting of at most 8 elements, and
/// positions 1 to 999 999 per Period (the XSD's limit).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct Limits {
    /// The most bytes read from the input. Default 64 MiB.
    pub max_document_bytes: u64,
    /// The most points a document may hold, counted after filling A03 curves. Default 10 000 000.
    pub max_points: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { max_document_bytes: 64 * 1024 * 1024, max_points: 10_000_000 }
    }
}

impl Limits {
    /// The defaults with another byte limit.
    pub fn max_document_bytes(self, n: u64) -> Self {
        Limits { max_document_bytes: n, ..self }
    }

    /// The defaults with another point limit.
    pub fn max_points(self, n: u64) -> Self {
        Limits { max_points: n, ..self }
    }
}

pub(crate) const MAX_TEXT: usize = 4 * 1024;
pub(crate) const MAX_DEPTH: usize = 8;
pub(crate) const MAX_POSITION: u32 = 999_999;

/// What an answer holds.
#[derive(Debug)]
#[allow(clippy::large_enum_variant, reason = "built once per answer and matched at once")]
pub enum Response<R> {
    /// A data document (`Publication_MarketDocument` or `GL_MarketDocument`): its series, one at
    /// a time.
    Series(SeriesReader<R>),
    /// An acknowledgement saying there are no data for the query.
    NoData(Acknowledgement),
    /// Any other acknowledgement: the platform refused the query.
    Refused(Acknowledgement),
}

impl<R: BufRead> Response<R> {
    /// All series, or an empty list for no data, or the refusal as [`Error::Refused`].
    pub fn into_series(self) -> Result<Vec<Series>, Error> {
        match self {
            Response::Series(r) => r.collect(),
            Response::NoData(_) => Ok(Vec::new()),
            Response::Refused(a) => Err(Error::Refused(a)),
        }
    }
}

/// Read an answer with the default [`Limits`].
pub fn read<R: BufRead>(input: R) -> Result<Response<R>, Error> {
    read_with(input, Limits::default())
}

/// Read an answer.
pub fn read_with<R: BufRead>(input: R, limits: Limits) -> Result<Response<R>, Error> {
    read_inner(input, limits, None)
}

pub(crate) fn read_inner<R: BufRead>(
    mut input: R,
    limits: Limits,
    status: Option<u16>,
) -> Result<Response<R>, Error> {
    sniff(&mut input, status)?;
    let mut events = Events::new(input, limits);
    let root = match events.next()? {
        Ev::Start(_) => events.root.clone(),
        Ev::End(_) => return Err(Error::document("end tag before the root")),
        Ev::Eof => return Err(Error::document("empty document")),
    };
    match root.as_str() {
        "Publication_MarketDocument" | "GL_MarketDocument" => {
            let gl = root == "GL_MarketDocument";
            let (document, pending) = document::read_header(&mut events, gl)?;
            let (pending, done) = match pending {
                document::After::Series => (true, false),
                document::After::End => (false, true),
            };
            Ok(Response::Series(SeriesReader { events, document, pending, index: 0, points: 0, done }))
        }
        "Acknowledgement_MarketDocument" => {
            let ack = ack::read(&mut events, status)?;
            if ack.refusal == Refusal::NoData {
                Ok(Response::NoData(ack))
            } else {
                Ok(Response::Refused(ack))
            }
        }
        _ => Err(Error::UnknownRoot(escape_quoted(root.as_bytes()))),
    }
}

/// Refuse what is not XML before parsing: a ZIP archive, an HTML page, plain text.
fn sniff<R: BufRead>(input: &mut R, status: Option<u16>) -> Result<(), Error> {
    let head = input.fill_buf()?;
    if head.starts_with(b"PK\x03\x04") {
        return Err(Error::UnexpectedZip);
    }
    let body = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head);
    match body.iter().find(|b| !b.is_ascii_whitespace()) {
        Some(b'<') => Ok(()),
        None if head.is_empty() => Err(Error::NotXml { status, head: String::new() }),
        _ => Err(Error::NotXml { status, head: escape_quoted(head.get(..200).unwrap_or(head)) }),
    }
}

/// The series of a data document, one at a time.
#[derive(Debug)]
pub struct SeriesReader<R> {
    events: Events<R>,
    document: Document,
    /// The header reader stopped at the first `<TimeSeries>`.
    pending: bool,
    index: usize,
    points: u64,
    done: bool,
}

impl<R: BufRead> SeriesReader<R> {
    /// The document's header.
    pub fn document(&self) -> &Document {
        &self.document
    }

    fn next_series(&mut self) -> Result<Option<Series>, Error> {
        loop {
            if self.pending {
                self.pending = false;
                let s = series::read(&mut self.events, self.index, &self.document, &mut self.points)?;
                self.index = self.index.saturating_add(1);
                return Ok(Some(s));
            }
            match self.events.next()? {
                Ev::Start(Tag::TimeSeries) if self.events.depth == 2 => self.pending = true,
                Ev::Start(_) => self.events.skip()?,
                Ev::End(_) if self.events.depth == 0 => {
                    self.events.expect_eof()?;
                    return Ok(None);
                }
                Ev::End(_) => {}
                Ev::Eof => return Err(Error::document("the document ends before its root closes")),
            }
        }
    }
}

impl<R: BufRead> Iterator for SeriesReader<R> {
    type Item = Result<Series, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        let r = self.next_series().transpose();
        if !matches!(r, Some(Ok(_))) {
            self.done = true;
        }
        r
    }
}

/// The elements the reader knows, by local name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Tag {
    MRid,
    RevisionNumber,
    Type,
    ProcessType,
    CreatedDateTime,
    Sender,
    Receiver,
    DocumentInterval,
    Start,
    End,
    TimeSeries,
    BusinessType,
    CurveType,
    ObjectAggregation,
    InDomain,
    OutDomain,
    ContractType,
    AuctionType,
    Currency,
    PriceUnit,
    QuantityUnit,
    Sequence,
    MktPsrType,
    PsrType,
    PowerSystemResources,
    Name,
    RegisteredResource,
    RegisteredResourceName,
    Updated,
    Period,
    TimeInterval,
    Resolution,
    Point,
    Position,
    PriceAmount,
    Quantity,
    Reason,
    Code,
    Text,
    Other,
}

impl Tag {
    fn of(name: &str) -> Tag {
        match name {
            "mRID" => Tag::MRid,
            "revisionNumber" => Tag::RevisionNumber,
            "type" => Tag::Type,
            "process.processType" => Tag::ProcessType,
            "createdDateTime" => Tag::CreatedDateTime,
            "sender_MarketParticipant.mRID" => Tag::Sender,
            "receiver_MarketParticipant.mRID" => Tag::Receiver,
            "period.timeInterval" | "time_Period.timeInterval" => Tag::DocumentInterval,
            "start" => Tag::Start,
            "end" => Tag::End,
            "TimeSeries" => Tag::TimeSeries,
            "businessType" => Tag::BusinessType,
            "curveType" => Tag::CurveType,
            "objectAggregation" => Tag::ObjectAggregation,
            "in_Domain.mRID" | "inBiddingZone_Domain.mRID" => Tag::InDomain,
            "out_Domain.mRID" | "outBiddingZone_Domain.mRID" => Tag::OutDomain,
            "contract_MarketAgreement.type" => Tag::ContractType,
            "auction.type" => Tag::AuctionType,
            "currency_Unit.name" => Tag::Currency,
            "price_Measure_Unit.name" => Tag::PriceUnit,
            "quantity_Measure_Unit.name" => Tag::QuantityUnit,
            "classificationSequence_AttributeInstanceComponent.position" => Tag::Sequence,
            "MktPSRType" => Tag::MktPsrType,
            "psrType" => Tag::PsrType,
            "PowerSystemResources" => Tag::PowerSystemResources,
            "name" => Tag::Name,
            "registeredResource.mRID" => Tag::RegisteredResource,
            "registeredResource.name" => Tag::RegisteredResourceName,
            "update_DateAndOrTime.dateTime" => Tag::Updated,
            "Period" => Tag::Period,
            "timeInterval" => Tag::TimeInterval,
            "resolution" => Tag::Resolution,
            "Point" => Tag::Point,
            "position" => Tag::Position,
            "price.amount" => Tag::PriceAmount,
            "quantity" => Tag::Quantity,
            "Reason" => Tag::Reason,
            "code" => Tag::Code,
            "text" => Tag::Text,
            _ => Tag::Other,
        }
    }
}

/// A reader event: an element starts, or ends with the text it held.
#[derive(Debug)]
pub(crate) enum Ev {
    Start(Tag),
    /// The element's text (empty for an element with children).
    End(Tag),
    Eof,
}

/// A `BufRead` that counts what is consumed and stops at the byte limit.
#[derive(Debug)]
struct Counted<R> {
    inner: R,
    read: u64,
    max: u64,
    exceeded: bool,
}

impl<R: BufRead> std::io::Read for Counted<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let available = self.fill_buf()?;
        let n = available.len().min(buf.len());
        if let (Some(dst), Some(src)) = (buf.get_mut(..n), available.get(..n)) {
            dst.copy_from_slice(src);
        }
        self.consume(n);
        Ok(n)
    }
}

impl<R: BufRead> BufRead for Counted<R> {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        let left = self.max.saturating_sub(self.read);
        let buf = self.inner.fill_buf()?;
        if left == 0 && !buf.is_empty() {
            self.exceeded = true;
            return Err(std::io::Error::other("max_document_bytes exceeded"));
        }
        let n = usize::try_from(left).unwrap_or(usize::MAX).min(buf.len());
        Ok(buf.get(..n).unwrap_or(buf))
    }

    fn consume(&mut self, n: usize) {
        self.read = self.read.saturating_add(n as u64);
        self.inner.consume(n);
    }
}

/// The bounded event stream under every part of the reader.
pub(crate) struct Events<R> {
    reader: quick_xml::Reader<Counted<R>>,
    buf: Vec<u8>,
    /// The depth after the last event: 1 inside the root.
    pub(crate) depth: usize,
    stack: Vec<Tag>,
    /// The text since the last start or end tag.
    acc: String,
    /// The text of the element that just ended, trimmed.
    pub(crate) text: String,
    /// The root's local name and default namespace.
    pub(crate) root: String,
    pub(crate) namespace: String,
    pub(crate) limits: Limits,
}

impl<R> core::fmt::Debug for Events<R> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Events").field("depth", &self.depth).field("root", &self.root).finish_non_exhaustive()
    }
}

impl<R: BufRead> Events<R> {
    fn new(input: R, limits: Limits) -> Self {
        let counted = Counted { inner: input, read: 0, max: limits.max_document_bytes, exceeded: false };
        let mut reader = quick_xml::Reader::from_reader(counted);
        let config = reader.config_mut();
        config.expand_empty_elements = true;
        config.check_end_names = true;
        Events {
            reader,
            buf: Vec::new(),
            depth: 0,
            stack: Vec::new(),
            acc: String::new(),
            text: String::new(),
            root: String::new(),
            namespace: String::new(),
            limits,
        }
    }

    /// The tag of the element `levels` above the current one (0: the current element).
    pub(crate) fn parent(&self, levels: usize) -> Option<Tag> {
        self.stack.len().checked_sub(levels.saturating_add(1)).and_then(|i| self.stack.get(i)).copied()
    }

    fn error(&self, e: quick_xml::Error) -> Error {
        if self.reader.get_ref().exceeded {
            return Error::Limit { limit: "max_document_bytes", series: None };
        }
        if let quick_xml::Error::Io(io) = &e {
            return Error::Io(std::io::Error::new(io.kind(), std::string::ToString::to_string(&io)));
        }
        let at = self.reader.buffer_position();
        Error::document(std::format!(
            "malformed XML at byte {at}: {}",
            escape_quoted(std::string::ToString::to_string(&e).as_bytes())
        ))
    }

    fn push_text(acc: &mut String, text: &str) -> Result<(), Error> {
        if acc.is_empty() && text.bytes().all(|b| b.is_ascii_whitespace()) {
            return Ok(());
        }
        if acc.len().saturating_add(text.len()) > MAX_TEXT {
            return Err(Error::Limit { limit: "text", series: None });
        }
        acc.push_str(text);
        Ok(())
    }

    pub(crate) fn next(&mut self) -> Result<Ev, Error> {
        loop {
            self.buf.clear();
            let event = match self.reader.read_event_into(&mut self.buf) {
                Ok(e) => e,
                Err(e) => return Err(self.error(e)),
            };
            match event {
                Event::Start(e) => {
                    let tag = Tag::of(e.local_name().as_ref());
                    if self.depth == 0 {
                        if !self.root.is_empty() {
                            return Err(Error::document("more than one root element"));
                        }
                        self.root = e.local_name().as_ref().into();
                        if self.root.len() > 100 {
                            let cut = (0..=100).rev().find(|&i| self.root.is_char_boundary(i)).unwrap_or(0);
                            self.root.truncate(cut);
                        }
                        for a in e.attributes().flatten() {
                            if a.key.as_ref() == "xmlns" && a.value.len() <= MAX_TEXT {
                                self.namespace = a.value.into_owned();
                            }
                        }
                    }
                    self.depth = self.depth.saturating_add(1);
                    if self.depth > MAX_DEPTH {
                        return Err(Error::Limit { limit: "depth", series: None });
                    }
                    self.stack.push(tag);
                    self.acc.clear();
                    return Ok(Ev::Start(tag));
                }
                Event::End(_) => {
                    self.depth = self.depth.saturating_sub(1);
                    let tag = self.stack.pop().unwrap_or(Tag::Other);
                    self.text.clear();
                    self.text.push_str(self.acc.trim());
                    self.acc.clear();
                    return Ok(Ev::End(tag));
                }
                Event::Text(t) => {
                    let text = t.into_inner();
                    if self.depth == 0 {
                        if text.bytes().all(|b| b.is_ascii_whitespace()) {
                            continue;
                        }
                        return Err(Error::document("text outside the root element"));
                    }
                    Self::push_text(&mut self.acc, &text)?;
                }
                Event::CData(t) => {
                    Self::push_text(&mut self.acc, &t.into_inner())?;
                }
                Event::GeneralRef(r) => {
                    let c = if r.is_char_ref() {
                        r.resolve_char_ref().ok().flatten()
                    } else {
                        match r.as_ref() {
                            "amp" => Some('&'),
                            "lt" => Some('<'),
                            "gt" => Some('>'),
                            "apos" => Some('\''),
                            "quot" => Some('"'),
                            _ => None,
                        }
                    };
                    let c =
                        c.ok_or_else(|| Error::document("an entity other than the five predefined ones"))?;
                    let mut b = [0u8; 4];
                    Self::push_text(&mut self.acc, c.encode_utf8(&mut b))?;
                }
                Event::DocType(_) => return Err(Error::document("DOCTYPE is not accepted")),
                Event::Empty(_) => return Err(Error::document("unexpected empty element")),
                Event::Decl(_) | Event::PI(_) | Event::Comment(_) => {}
                Event::Eof => {
                    if self.depth != 0 {
                        return Err(Error::document("the document ends inside an element"));
                    }
                    return Ok(Ev::Eof);
                }
            }
        }
    }

    /// Skip the element that just started, with everything inside it.
    pub(crate) fn skip(&mut self) -> Result<(), Error> {
        let depth = self.depth;
        while self.depth >= depth {
            if let Ev::Eof = self.next()? {
                return Err(Error::document("the document ends inside an element"));
            }
        }
        Ok(())
    }

    /// After the root closed: nothing but whitespace, comments and processing instructions.
    pub(crate) fn expect_eof(&mut self) -> Result<(), Error> {
        match self.next()? {
            Ev::Eof => Ok(()),
            _ => Err(Error::document("content after the root element")),
        }
    }

    /// The text of the element that just ended.
    pub(crate) fn take_text(&mut self) -> String {
        core::mem::take(&mut self.text)
    }
}
