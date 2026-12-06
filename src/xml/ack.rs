//! Acknowledgements: the platform's "no data" and refusals.

use super::document::time;
use super::{Ev, Events, Tag};
use crate::error::escape_quoted;
use crate::{Code, Error, Resolution};
use jiff::Timestamp;
use std::boxed::Box;
use std::io::BufRead;
use std::string::String;

/// An `Acknowledgement_MarketDocument`: the platform's answer when it has no data or refuses.
#[derive(Clone, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub struct Acknowledgement {
    /// The acknowledgement's identifier (the platform cuts it to 15 characters).
    pub mrid: Box<str>,
    /// When it was created.
    pub created: Option<Timestamp>,
    /// The reason code; the platform sends `999` for every case.
    pub code: Code,
    /// The reason text, verbatim (control characters escaped, at most 200 bytes).
    pub text: String,
    /// What the text says, as far as it can be told.
    pub refusal: Refusal,
}

/// What an acknowledgement means. The platform's reason code is the same for every case, so this
/// is read from the HTTP status and the text, best-effort; the text is always kept.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub enum Refusal {
    /// No data for the query.
    NoData,
    /// The token is missing or invalid.
    Unauthorized,
    /// Too many requests; `until` when the text names the end of the ban.
    RateLimited {
        /// When the ban ends.
        until: Option<Timestamp>,
    },
    /// The query asks for more documents than the platform answers at once.
    TooMuchData {
        /// The most the platform allows, when the text names it.
        allowed: Option<u32>,
    },
    /// The range is longer than the item's longest period.
    PeriodTooLong {
        /// The longest period, when the text names it.
        max: Option<Resolution>,
    },
    /// The parameters do not make a valid query.
    InvalidQuery,
    /// Anything else.
    Other,
}

pub(crate) fn read<R: BufRead>(
    events: &mut Events<R>,
    status: Option<u16>,
) -> Result<Acknowledgement, Error> {
    let mut mrid = String::new();
    let mut created = None;
    let mut code = None;
    let mut text = None;
    loop {
        match events.next()? {
            Ev::Start(Tag::Reason) if events.depth == 2 => {}
            Ev::Start(Tag::Code | Tag::Text) if events.depth == 3 => {}
            Ev::Start(_) if events.depth >= 2 => events.skip()?,
            Ev::Start(_) => {}
            Ev::End(tag) => {
                let depth = events.depth;
                let t = events.take_text();
                match (depth, tag) {
                    (0, _) => {
                        events.expect_eof()?;
                        break;
                    }
                    (1, Tag::MRid) => mrid = t,
                    (1, Tag::CreatedDateTime) => created = time(&t, "createdDateTime").ok(),
                    // The first Reason counts.
                    (2, Tag::Code) if code.is_none() => code = Code::new(&t).ok(),
                    (2, Tag::Text) if text.is_none() => text = Some(t),
                    _ => {}
                }
            }
            Ev::Eof => return Err(Error::document("the acknowledgement ends before its root closes")),
        }
    }
    let text = text.unwrap_or_default();
    let refusal = classify(status, &text);
    Ok(Acknowledgement {
        mrid: mrid.into_boxed_str(),
        created,
        code: code.unwrap_or(Code::known("999")),
        text: escape_quoted(text.as_bytes()),
        refusal,
    })
}

/// Classify an acknowledgement by HTTP status and text.
pub fn classify(status: Option<u16>, text: &str) -> Refusal {
    let lower = text.to_ascii_lowercase();
    if lower.contains("no matching data") {
        return Refusal::NoData;
    }
    if status == Some(401) || lower.contains("unauthorized") || lower.contains("authentication failed") {
        return Refusal::Unauthorized;
    }
    if status == Some(429) || lower.contains("banned") || lower.contains("max allowed requests") {
        let until = lower.find("until").and_then(|i| text.get(i.saturating_add(5)..)).and_then(|rest| {
            let rest = rest.trim_start();
            let end = rest.find(|c: char| c.is_whitespace() || c == ',' || c == ')').unwrap_or(rest.len());
            rest.get(..end).map(|s| s.trim_end_matches('.')).and_then(|s| s.parse::<Timestamp>().ok())
        });
        return Refusal::RateLimited { until };
    }
    if lower.contains("maximum allowed period") || lower.contains("period too long") {
        let max = text.split('\'').nth(1).and_then(|s| s.parse().ok());
        return Refusal::PeriodTooLong { max };
    }
    if lower.contains("exceeds the allowed") || lower.contains("exceeds allowed") {
        let allowed = lower
            .find("maximum (")
            .and_then(|i| lower.get(i.saturating_add(9)..))
            .and_then(|rest| rest.split(')').next())
            .and_then(|n| n.trim().parse().ok());
        return Refusal::TooMuchData { allowed };
    }
    if status == Some(400)
        || lower.contains("invalid")
        || lower.contains("not valid")
        || lower.contains("mandatory")
    {
        return Refusal::InvalidQuery;
    }
    Refusal::Other
}
