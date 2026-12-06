//! Errors.

use core::fmt;

/// A value that could not be parsed. Names what was expected; never contains the input.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ParseError {
    expected: &'static str,
}

impl ParseError {
    pub(crate) const fn new(expected: &'static str) -> Self {
        ParseError { expected }
    }

    /// What was expected, such as `"EIC (16 characters of A-Z, 0-9, -)"`.
    pub fn expected(&self) -> &'static str {
        self.expected
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid value: expected {}", self.expected)
    }
}

impl core::error::Error for ParseError {}

#[cfg(feature = "transparency")]
pub use self::std_error::*;

#[cfg(feature = "transparency")]
mod std_error {
    use super::ParseError;
    use crate::xml::{Acknowledgement, Refusal};
    use core::fmt;
    use std::string::String;

    /// Everything that can go wrong in a query, the reader or the client.
    ///
    /// No variant contains the token. Text quoted from a response is escaped and at most 200
    /// bytes long.
    #[derive(Debug)]
    #[non_exhaustive]
    pub enum Error {
        /// The platform answered with an acknowledgement other than "no data".
        /// [`Error::refusal`] says what kind.
        Refused(Acknowledgement),
        /// A document the reader cannot accept: malformed XML, or data whose meaning would be
        /// guessed (a position out of range, an A01 gap, an unknown curve type, …).
        Document {
            /// The index of the series in the document, from 0.
            series: Option<usize>,
            /// The index of the Period in the series, from 0.
            period: Option<usize>,
            /// The point's position.
            position: Option<u32>,
            /// What is wrong.
            reason: String,
        },
        /// A bound was exceeded.
        Limit {
            /// Which: `max_document_bytes`, `max_points`, `text`, `depth`, `positions`.
            limit: &'static str,
            /// The index of the series, if inside one.
            series: Option<usize>,
        },
        /// The body is not XML. `head` is its first 200 bytes, escaped.
        NotXml {
            /// The HTTP status, when the body came from the client.
            status: Option<u16>,
            /// The start of the body.
            head: String,
        },
        /// The body is a ZIP archive; this version reads no ZIP answers.
        UnexpectedZip,
        /// The document's root is not one this version reads (escaped).
        UnknownRoot(String),
        /// The HTTP request failed (connection, TLS, timeout). Contains no URL.
        Http(String),
        /// An HTTP status other than success without a readable body.
        Status {
            /// The status.
            status: u16,
            /// The start of the body, escaped.
            head: String,
        },
        /// Paging reached the configured `max_offset` with more series to come.
        OffsetCeiling(u32),
        /// The client is misconfigured: no token, a base URL that is not HTTPS, ….
        Config(&'static str),
        /// A value could not be parsed.
        Parse(ParseError),
        /// Reading the input failed.
        Io(std::io::Error),
    }

    impl Error {
        /// The kind of refusal, when the platform refused.
        pub fn refusal(&self) -> Option<&Refusal> {
            match self {
                Error::Refused(a) => Some(&a.refusal),
                _ => None,
            }
        }

        pub(crate) fn document(reason: impl Into<String>) -> Self {
            Error::Document { series: None, period: None, position: None, reason: reason.into() }
        }
    }

    impl fmt::Display for Error {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            match self {
                Error::Refused(a) => write!(f, "refused by the platform ({}): {}", a.code, a.text),
                Error::Document { series, period, position, reason } => {
                    f.write_str("invalid document")?;
                    if let Some(s) = series {
                        write!(f, ", series {s}")?;
                    }
                    if let Some(p) = period {
                        write!(f, ", period {p}")?;
                    }
                    if let Some(p) = position {
                        write!(f, ", position {p}")?;
                    }
                    write!(f, ": {reason}")
                }
                Error::Limit { limit, series } => {
                    write!(f, "limit exceeded: {limit}")?;
                    if let Some(s) = series {
                        write!(f, " (series {s})")?;
                    }
                    Ok(())
                }
                Error::NotXml { status: Some(s), head } => write!(f, "HTTP {s}, body is not XML: {head}"),
                Error::NotXml { status: None, head } => write!(f, "not XML: {head}"),
                Error::UnexpectedZip => {
                    f.write_str("the answer is a ZIP archive, which this version does not read")
                }
                Error::UnknownRoot(r) => write!(f, "unknown document root {r}"),
                Error::Http(e) => write!(f, "HTTP request failed: {e}"),
                Error::Status { status, head } => write!(f, "HTTP {status}: {head}"),
                Error::OffsetCeiling(n) => write!(f, "paging reached offset {n} with more series to come"),
                Error::Config(e) => write!(f, "configuration: {e}"),
                Error::Parse(e) => e.fmt(f),
                Error::Io(e) => write!(f, "reading failed: {e}"),
            }
        }
    }

    impl std::error::Error for Error {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            match self {
                Error::Io(e) => Some(e),
                Error::Parse(e) => Some(e),
                _ => None,
            }
        }
    }

    impl From<ParseError> for Error {
        fn from(e: ParseError) -> Self {
            Error::Parse(e)
        }
    }

    impl From<std::io::Error> for Error {
        fn from(e: std::io::Error) -> Self {
            Error::Io(e)
        }
    }

    /// Text from a response, safe to show: control characters and non-ASCII escaped, at most
    /// 200 bytes, cut on a character boundary with `…`.
    pub(crate) fn escape_quoted(bytes: &[u8]) -> String {
        const MAX: usize = 200;
        let text = String::from_utf8_lossy(bytes);
        let mut out = String::new();
        for c in text.chars() {
            let piece: String = if c.is_ascii_graphic() || c == ' ' {
                c.into()
            } else if c == '\n' || c == '\r' || c == '\t' {
                ' '.into()
            } else {
                c.escape_unicode().collect()
            };
            if out.len().saturating_add(piece.len()) > MAX {
                out.push('…');
                return out;
            }
            out.push_str(&piece);
        }
        out
    }
}
