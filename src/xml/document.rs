//! The header of a data document.

use super::{Ev, Events, Tag};
use crate::time::parse_timestamp;
use crate::{DocumentType, Eic, Error, ProcessType, TimeRange};
use jiff::Timestamp;
use std::boxed::Box;
use std::io::BufRead;

/// The header of a `Publication_MarketDocument` or `GL_MarketDocument`.
#[derive(Clone, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub struct Document {
    /// The document's identifier.
    pub mrid: Box<str>,
    /// The revision.
    pub revision: Option<u32>,
    /// The document type, such as `A44`.
    pub document_type: DocumentType,
    /// The process type, such as `A16` (realised); GL documents carry it.
    pub process_type: Option<ProcessType>,
    /// When the platform created the document.
    pub created: Option<Timestamp>,
    /// The interval the document covers (`period.timeInterval` or `time_Period.timeInterval`).
    pub interval: Option<TimeRange>,
    /// The sender (the platform).
    pub sender: Option<Eic>,
    /// The receiver.
    pub receiver: Option<Eic>,
    /// The root element's namespace, which names the schema version.
    pub namespace: Box<str>,
    /// Whether the document is a `GL_MarketDocument` (generation and load).
    pub generation_load: bool,
}

/// Where the header stopped.
pub(crate) enum After {
    /// At the start of the first `TimeSeries`.
    Series,
    /// At the end of the document: no series.
    End,
}

pub(crate) fn read_header<R: BufRead>(events: &mut Events<R>, gl: bool) -> Result<(Document, After), Error> {
    let mut mrid = None;
    let mut revision = None;
    let mut document_type = None;
    let mut process_type = None;
    let mut created = None;
    let mut sender = None;
    let mut receiver = None;
    let (mut start, mut end) = (None, None);
    let after = loop {
        match events.next()? {
            Ev::Start(Tag::TimeSeries) if events.depth == 2 => break After::Series,
            Ev::Start(Tag::DocumentInterval | Tag::Start | Tag::End) => {}
            Ev::Start(tag) if events.depth == 2 && is_header_field(tag) => {}
            Ev::Start(_) => events.skip()?,
            Ev::End(tag) => {
                if events.depth == 0 {
                    events.expect_eof()?;
                    break After::End;
                }
                let in_interval = events.parent(0) == Some(Tag::DocumentInterval);
                let text = events.take_text();
                match tag {
                    Tag::MRid if events.depth == 1 => mrid = Some(text),
                    Tag::RevisionNumber => revision = Some(number(&text, "revisionNumber")?),
                    Tag::Type => document_type = Some(code::<DocumentType>(&text, "type")?),
                    Tag::ProcessType => {
                        process_type = Some(code::<ProcessType>(&text, "process.processType")?)
                    }
                    Tag::CreatedDateTime => created = Some(time(&text, "createdDateTime")?),
                    Tag::Sender => sender = Some(eic(&text, "sender_MarketParticipant.mRID")?),
                    Tag::Receiver => receiver = Some(eic(&text, "receiver_MarketParticipant.mRID")?),
                    Tag::Start if in_interval => start = Some(time(&text, "start")?),
                    Tag::End if in_interval => end = Some(time(&text, "end")?),
                    _ => {}
                }
            }
            Ev::Eof => return Err(Error::document("the document ends before its root closes")),
        }
    };
    let interval = match (start, end) {
        (Some(s), Some(e)) => Some(
            TimeRange::exact(s, e)
                .ok_or_else(|| Error::document("the document's interval ends before it starts"))?,
        ),
        _ => None,
    };
    let document = Document {
        mrid: mrid.unwrap_or_default().into_boxed_str(),
        revision,
        document_type: document_type.ok_or_else(|| Error::document("the document has no type"))?,
        process_type,
        created,
        interval,
        sender,
        receiver,
        namespace: core::mem::take(&mut events.namespace).into_boxed_str(),
        generation_load: gl,
    };
    Ok((document, after))
}

fn is_header_field(tag: Tag) -> bool {
    matches!(
        tag,
        Tag::MRid
            | Tag::RevisionNumber
            | Tag::Type
            | Tag::ProcessType
            | Tag::CreatedDateTime
            | Tag::Sender
            | Tag::Receiver
            | Tag::DocumentInterval
    )
}

pub(crate) fn number(text: &str, what: &str) -> Result<u32, Error> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::document(std::format!("{what} is not a whole number")));
    }
    text.parse().map_err(|_| Error::document(std::format!("{what} is out of range")))
}

pub(crate) fn code<T: core::str::FromStr>(text: &str, what: &str) -> Result<T, Error> {
    text.parse().map_err(|_| Error::document(std::format!("{what} is not a code")))
}

pub(crate) fn time(text: &str, what: &str) -> Result<Timestamp, Error> {
    parse_timestamp(text)
        .ok_or_else(|| Error::document(std::format!("{what} is not a UTC time such as 2026-01-01T00:00Z")))
}

pub(crate) fn eic(text: &str, what: &str) -> Result<Eic, Error> {
    Eic::new(text).map_err(|_| Error::document(std::format!("{what} is not an EIC")))
}
