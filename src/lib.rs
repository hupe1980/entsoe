//! The ENTSO-E Transparency Platform for Rust.
//!
//! This first release holds the document types of the first scope and the time
//! resolutions the platform uses, from the code lists of the ENTSO-E EDI library. Queries
//! and the parsers for `Publication_MarketDocument` and `GL_MarketDocument`
//! (IEC 62325-451-6) follow.
#![no_std]
#![forbid(unsafe_code)]

/// A Transparency Platform document type (code list `DocumentType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DocumentType {
    /// `A44`: price document, for example the day-ahead prices.
    PriceDocument,
    /// `A65`: system total load.
    SystemTotalLoad,
    /// `A75`: actual generation per production type.
    ActualGenerationPerType,
}

impl DocumentType {
    /// The code on the wire.
    pub const fn code(self) -> &'static str {
        match self {
            Self::PriceDocument => "A44",
            Self::SystemTotalLoad => "A65",
            Self::ActualGenerationPerType => "A75",
        }
    }

    /// The document type for a code, or `None` for a code this release does not model.
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "A44" => Some(Self::PriceDocument),
            "A65" => Some(Self::SystemTotalLoad),
            "A75" => Some(Self::ActualGenerationPerType),
            _ => None,
        }
    }
}

/// The resolution of a time series period: the length of one position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Resolution {
    /// `PT15M`: a quarter hour.
    QuarterHour,
    /// `PT30M`: half an hour.
    HalfHour,
    /// `PT60M`: an hour.
    Hour,
}

impl Resolution {
    /// Parses the ISO 8601 duration the platform writes (`PT15M`, `PT30M`, `PT60M`).
    ///
    /// Returns `None` for anything else, including equivalent spellings such as `PT1H`
    /// that the platform does not send.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "PT15M" => Some(Self::QuarterHour),
            "PT30M" => Some(Self::HalfHour),
            "PT60M" => Some(Self::Hour),
            _ => None,
        }
    }

    /// The duration as written on the wire.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::QuarterHour => "PT15M",
            Self::HalfHour => "PT30M",
            Self::Hour => "PT60M",
        }
    }

    /// The length of one position in minutes.
    pub const fn minutes(self) -> u32 {
        match self {
            Self::QuarterHour => 15,
            Self::HalfHour => 30,
            Self::Hour => 60,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_types_round_trip() {
        for t in [
            DocumentType::PriceDocument,
            DocumentType::SystemTotalLoad,
            DocumentType::ActualGenerationPerType,
        ] {
            assert_eq!(DocumentType::from_code(t.code()), Some(t));
        }
        for code in ["", "a44", "A44 ", "A99"] {
            assert_eq!(DocumentType::from_code(code), None, "{code}");
        }
    }

    #[test]
    fn resolutions_round_trip() {
        for r in [Resolution::QuarterHour, Resolution::HalfHour, Resolution::Hour] {
            assert_eq!(Resolution::parse(r.as_str()), Some(r));
        }
        assert_eq!(Resolution::Hour.minutes(), 60);
        for text in ["", "PT1H", "PT15m", "P1D", "PT15M "] {
            assert_eq!(Resolution::parse(text), None, "{text}");
        }
    }
}
