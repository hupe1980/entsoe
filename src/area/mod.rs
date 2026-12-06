//! Energy Identification Codes and the named areas.

use crate::ParseError;
use core::fmt;
use core::str::FromStr;
use jiff::civil::Date;

mod generated;

/// An Energy Identification Code (EIC): 16 characters of `A–Z`, `0–9` and `-`, such as
/// `10Y1001A1001A82H`.
///
/// The shape is checked when parsing; the check character is reported by
/// [`has_valid_check_char`](Self::has_valid_check_char) and not enforced, because the platform
/// is the authority on which codes exist.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Eic([u8; 16]);

impl Eic {
    /// Parse an EIC.
    #[allow(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        reason = "i < 16 = b.len() = out.len()"
    )]
    pub const fn new(s: &str) -> Result<Eic, ParseError> {
        let b = s.as_bytes();
        if b.len() != 16 {
            return Err(ParseError::new("EIC (16 characters of A-Z, 0-9, -)"));
        }
        let mut out = [0u8; 16];
        let mut i = 0;
        while i < 16 {
            let c = b[i];
            if !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'-') {
                return Err(ParseError::new("EIC (16 characters of A-Z, 0-9, -)"));
            }
            out[i] = c;
            i += 1;
        }
        Ok(Eic(out))
    }

    /// For the generated constants: an EIC checked by the generator.
    pub(crate) const fn from_static(s: &str) -> Eic {
        match Eic::new(s) {
            Ok(e) => e,
            Err(_) => Eic([b'-'; 16]),
        }
    }

    /// The code as text.
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.0).unwrap_or("")
    }

    /// Whether the 16th character is the check character ENTSO-E's algorithm gives for the first
    /// fifteen. A prefix whose check computes to `-` has no valid check character (ENTSO-E does
    /// not issue such codes).
    ///
    /// Reported, not enforced: of the 75 642 codes in ENTSO-E's published EIC lists
    /// (2026-12-06), 13 active ones fail this check, e.g. `10YSE-4C-------R`.
    #[allow(clippy::arithmetic_side_effects, reason = "each value ≤ 36 · 16, sum ≤ 8 640; check ≤ 36")]
    pub fn has_valid_check_char(&self) -> bool {
        let value = |c: u8| -> u32 {
            match c {
                b'0'..=b'9' => u32::from(c - b'0'),
                b'A'..=b'Z' => u32::from(c - b'A') + 10,
                _ => 36,
            }
        };
        let sum: u32 = self.0.iter().take(15).zip((2..=16u32).rev()).map(|(&c, w)| value(c) * w).sum();
        let check = 36 - ((sum + 36) % 37);
        let expected = match check {
            0..=9 => b'0' + check as u8,
            10..=35 => b'A' + (check - 10) as u8,
            _ => return false,
        };
        self.0.last() == Some(&expected)
    }
}

impl FromStr for Eic {
    type Err = ParseError;
    fn from_str(s: &str) -> Result<Self, ParseError> {
        Eic::new(s)
    }
}

impl fmt::Display for Eic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Debug for Eic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match Area::from_eic(*self) {
            Some(a) => write!(f, "Eic({}, {})", self.as_str(), a.code),
            None => write!(f, "Eic({})", self.as_str()),
        }
    }
}

#[cfg(feature = "serde")]
impl serde::Serialize for Eic {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for Eic {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl serde::de::Visitor<'_> for V {
            type Value = Eic;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an EIC of 16 characters")
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Eic, E> {
                Eic::new(v).map_err(E::custom)
            }
        }
        d.deserialize_str(V)
    }
}

/// A named area: a bidding zone, country or control area with an [`Eic`].
///
/// The constants (`Area::DE_LU`, `Area::FR`, `Area::NO2`, …) cover the day-ahead coupling's
/// bidding zones, the other European zones, and a few countries and control areas. Any EIC
/// works where an area does: queries take `impl Into<Eic>`.
///
/// ```
/// use entsoe::Area;
/// assert_eq!("DE_LU".parse::<Area>().unwrap(), Area::DE_LU);
/// assert_eq!("10Y1001A1001A82H".parse::<Area>().unwrap(), Area::DE_LU);
/// assert_eq!(Area::DE_LU.name(), "Germany-Luxembourg");
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Area {
    eic: Eic,
    code: &'static str,
    name: &'static str,
    valid_until: Option<Date>,
}

impl Area {
    /// The area's EIC.
    pub const fn eic(&self) -> Eic {
        self.eic
    }

    /// The short code, which is also the constant's name: `DE_LU`.
    pub const fn code(&self) -> &'static str {
        self.code
    }

    /// The name: `Germany-Luxembourg`.
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// The last day the area existed, for retired zones such as `DE_AT_LU`.
    pub const fn valid_until(&self) -> Option<Date> {
        self.valid_until
    }

    /// The named area with this EIC.
    pub fn from_eic(eic: Eic) -> Option<Area> {
        generated::ALL.iter().find(|a| a.eic == eic).copied()
    }

    /// Every named area.
    pub fn all() -> &'static [Area] {
        generated::ALL
    }
}

impl From<Area> for Eic {
    fn from(a: Area) -> Eic {
        a.eic
    }
}

impl FromStr for Area {
    type Err = ParseError;
    /// The short code (`DE_LU`, `de-lu`) or the EIC.
    fn from_str(s: &str) -> Result<Self, ParseError> {
        let same = |code: &str| {
            code.len() == s.len()
                && code
                    .bytes()
                    .zip(s.bytes())
                    .all(|(a, b)| a.eq_ignore_ascii_case(&b) || (a == b'_' && b == b'-'))
        };
        if let Some(a) = generated::ALL.iter().find(|a| same(a.code)) {
            return Ok(*a);
        }
        Eic::new(s)
            .ok()
            .and_then(Area::from_eic)
            .ok_or(ParseError::new("area (a code such as DE_LU, or the EIC of a named area)"))
    }
}

impl fmt::Display for Area {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code)
    }
}

impl fmt::Debug for Area {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Area({})", self.code)
    }
}
