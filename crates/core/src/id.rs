//! A random identifier and how it is written.

use std::fmt;
use std::str::FromStr;

use rand_core::CryptoRng;
use serde::{Deserialize, Serialize};

/// What names a household, a member or an invitation. The random bytes come
/// from the caller: these rules make none of their own. The bytes as they are
/// are part of the signed list of members: never change this form.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Id([u8; 16]);

/// A text that is not an identifier as `Id` writes one.
#[derive(Debug, PartialEq, Eq)]
pub struct NotAnId;

impl Id {
    pub fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    pub(crate) fn random(rng: &mut impl CryptoRng) -> Self {
        let mut bytes = [0; 16];
        rng.fill_bytes(&mut bytes);
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

impl FromStr for Id {
    type Err = NotAnId;

    /// Only the written form, so that each identifier has one text.
    fn from_str(text: &str) -> Result<Self, NotAnId> {
        let text = text.as_bytes();
        let mut bytes = [0; 16];
        if text.len() != 2 * bytes.len() {
            return Err(NotAnId);
        }
        for (byte, pair) in bytes.iter_mut().zip(text.as_chunks::<2>().0) {
            *byte = digit(pair[0])? << 4 | digit(pair[1])?;
        }
        Ok(Self(bytes))
    }
}

/// The value of a lowercase hexadecimal digit.
fn digit(character: u8) -> Result<u8, NotAnId> {
    match character {
        b'0'..=b'9' => Ok(character - b'0'),
        b'a'..=b'f' => Ok(character - b'a' + 10),
        _ => Err(NotAnId),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BYTES: [u8; 16] = [
        0x00, 0x01, 0x09, 0x0a, 0x0f, 0x10, 0x7f, 0x80, 0x99, 0xa0, 0xab, 0xcd, 0xef, 0xf0, 0xfe,
        0xff,
    ];
    const WRITTEN: &str = "0001090a0f107f8099a0abcdeff0feff";

    #[test]
    fn an_identifier_reads_back_as_written() {
        let id = Id::from_bytes(BYTES);

        assert_eq!(id.to_string(), WRITTEN);
        assert_eq!(WRITTEN.parse(), Ok(id));
        assert_eq!(id.as_bytes(), &BYTES);
    }

    #[test]
    fn an_identifier_is_refused_in_any_other_form() {
        let short = &WRITTEN[1..];
        let others = [
            String::new(),
            short.to_owned(),
            format!("{WRITTEN}0"),
            WRITTEN.to_uppercase(),
            format!("+{short}"),
            format!(" {short}"),
            format!("{short} "),
            format!(" {WRITTEN} "),
            format!("g{short}"),
            // 32 bytes, but not 32 characters.
            format!("é{}", &WRITTEN[2..]),
        ];

        for other in others {
            assert_eq!(other.parse::<Id>(), Err(NotAnId), "{other:?}");
        }
    }
}
