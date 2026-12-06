//! The ENTSO-E code lists: `Code` and one enum per list.
//!
//! The enums are generated from the ENTSO-E code list (see [`CODE_LIST_VERSION`]). Each has an
//! `Other(Code)` variant, so a code published after this crate was built still reads.

use crate::ParseError;
use core::fmt;
use core::str::FromStr;

mod generated;
pub use generated::*;

/// A code from an ENTSO-E code list, such as `A44` or `B16`: one to eight ASCII letters and
/// digits, stored inline.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Code {
    bytes: [u8; 8],
    len: u8,
}

impl Code {
    /// The code `s`, if it is one to eight ASCII letters and digits.
    #[allow(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        reason = "i < b.len() ≤ 8 = bytes.len()"
    )]
    pub const fn new(s: &str) -> Result<Code, ParseError> {
        let b = s.as_bytes();
        if b.is_empty() || b.len() > 8 {
            return Err(ParseError::new("code (1 to 8 letters and digits)"));
        }
        let mut bytes = [0u8; 8];
        let mut i = 0;
        while i < b.len() {
            let c = b[i];
            if !c.is_ascii_alphanumeric() {
                return Err(ParseError::new("code (1 to 8 letters and digits)"));
            }
            bytes[i] = c;
            i += 1;
        }
        Ok(Code { bytes, len: b.len() as u8 })
    }

    /// The code as text.
    pub fn as_str(&self) -> &str {
        let len = usize::from(self.len).min(self.bytes.len());
        self.bytes.get(..len).and_then(|b| core::str::from_utf8(b).ok()).unwrap_or("")
    }

    /// For the generated code: a code known to be valid.
    pub(crate) const fn known(s: &str) -> Code {
        match Code::new(s) {
            Ok(c) => c,
            Err(_) => Code { bytes: [b'?'; 8], len: 1 },
        }
    }
}

impl FromStr for Code {
    type Err = ParseError;
    fn from_str(s: &str) -> Result<Self, ParseError> {
        Code::new(s)
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Debug for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Code({})", self.as_str())
    }
}

#[cfg(feature = "serde")]
impl serde::Serialize for Code {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for Code {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl serde::de::Visitor<'_> for V {
            type Value = Code;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a code of 1 to 8 letters and digits")
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Code, E> {
                Code::new(v).map_err(E::custom)
            }
        }
        d.deserialize_str(V)
    }
}

/// Defines one code-list enum. Used by the generated file.
macro_rules! code_list {
    (
        $(#[$meta:meta])*
        $name:ident {
            $( $(#[$vmeta:meta])* $variant:ident = $code:literal, $title:literal; )*
        }
    ) => {
        $(#[$meta])*
        ///
        /// `Display` and `FromStr` use the code; [`title`](Self::title) gives the list's name for it.
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        #[non_exhaustive]
        pub enum $name {
            $( $(#[$vmeta])* #[doc(alias = $code)] $variant, )*
            /// A code this version of the list does not have.
            Other($crate::Code),
        }

        impl $name {
            /// The code, such as `A44`.
            pub fn code(self) -> $crate::Code {
                match self {
                    $( Self::$variant => $crate::Code::known($code), )*
                    Self::Other(c) => c,
                }
            }

            /// The code list's title for this code; `None` for `Other`.
            pub fn title(self) -> Option<&'static str> {
                match self {
                    $( Self::$variant => Some($title), )*
                    Self::Other(_) => None,
                }
            }

            /// The variant for `code`; `Other` if this version of the list does not have it.
            pub fn from_code(code: $crate::Code) -> Self {
                match code.as_str() {
                    $( $code => Self::$variant, )*
                    _ => Self::Other(code),
                }
            }
        }

        impl core::str::FromStr for $name {
            type Err = $crate::ParseError;
            fn from_str(s: &str) -> Result<Self, $crate::ParseError> {
                $crate::Code::new(s).map(Self::from_code)
            }
        }

        impl core::fmt::Display for $name {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                f.write_str(self.code().as_str())
            }
        }

        impl From<$name> for $crate::Code {
            fn from(v: $name) -> $crate::Code {
                v.code()
            }
        }

        #[cfg(feature = "serde")]
        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_str(self.code().as_str())
            }
        }

        #[cfg(feature = "serde")]
        impl<'de> serde::Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                <$crate::Code as serde::Deserialize>::deserialize(d).map(Self::from_code)
            }
        }
    };
}
pub(crate) use code_list;
