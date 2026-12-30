//! Codes that people copy by hand and type: how they are written and read, and the one
//! that a new server asks for.

use std::fmt;

use zeroize::Zeroizing;

/// The characters of a code, 5 bits each: no I, L, O or U.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Writes the values of the characters, in groups of 4.
pub(crate) fn write(values: &[u8], f: &mut fmt::Formatter<'_>) -> fmt::Result {
    for (place, value) in values.iter().enumerate() {
        if place > 0 && place.is_multiple_of(4) {
            f.write_str("-")?;
        }
        write!(f, "{}", char::from(ALPHABET[usize::from(*value)]))?;
    }
    Ok(())
}

/// The values of so many characters, no fewer and no more.
///
/// Letters of either case, with any spaces, line ends and dashes anywhere, as pasted or
/// changed by a keyboard. The letters that a code never holds are read as the digits
/// they look like: O as 0, I and L as 1.
pub(crate) fn read<const LENGTH: usize>(text: &str) -> Option<Zeroizing<[u8; LENGTH]>> {
    let mut typed = Zeroizing::new([0; LENGTH]);
    let mut count = 0;
    for character in text.chars().filter(|c| !separates(*c)) {
        *typed.get_mut(count)? = value(character)?;
        count += 1;
    }
    (count == LENGTH).then_some(typed)
}

/// What may stand between the characters of a code: whitespace, a hyphen, one
/// that does not break, an en or em dash, or a minus.
fn separates(character: char) -> bool {
    character.is_whitespace()
        || matches!(
            character,
            '-' | '\u{2010}' | '\u{2011}' | '\u{2013}' | '\u{2014}' | '\u{2212}'
        )
}

fn value(character: char) -> Option<u8> {
    let character = match character.to_ascii_uppercase() {
        'O' => '0',
        'I' | 'L' => '1',
        other => other,
    };
    (0..32)
        .zip(ALPHABET)
        .find(|(_, letter)| char::from(**letter) == character)
        .map(|(value, _)| value)
}

/// What a new server says to whoever runs it, so that nobody else sets it up: 16
/// characters, which are 80 random bits. Nobody finds that by trying, so tries need no
/// limit.
#[cfg(any(test, feature = "server"))]
pub struct SetupCode(Zeroizing<[u8; 16]>);

#[cfg(any(test, feature = "server"))]
impl SetupCode {
    /// Each byte gives a character, with 5 of its bits.
    pub fn new(random: [u8; 16]) -> Self {
        Self(Zeroizing::new(random.map(|byte| byte & 0b1_1111)))
    }

    /// The code that someone typed, or `None` if it can be none.
    pub fn read(typed: &str) -> Option<Self> {
        read(typed).map(Self)
    }

    /// All that the server keeps of it, and what it compares.
    pub fn fingerprint(&self) -> [u8; 32] {
        crate::crypto::fingerprint("ritournelle/v1/setup-code", self.0.as_slice())
    }
}

/// Only to show it to whoever runs the server.
#[cfg(any(test, feature = "server"))]
impl fmt::Display for SetupCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write(self.0.as_slice(), f)
    }
}

#[cfg(any(test, feature = "server"))]
impl fmt::Debug for SetupCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SetupCode")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WRITTEN: &str = "0123-4567-89AZ-YXWV";

    fn code() -> SetupCode {
        // Only 5 bits of each count.
        let random = [0xe0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 31, 30, 29, 28, 0xfb];
        SetupCode::new(random)
    }

    #[test]
    fn a_setup_code_is_16_characters_in_4_groups() {
        assert_eq!(code().to_string(), WRITTEN);
        assert_eq!(format!("{:?}", code()), "SetupCode");
    }

    #[test]
    fn a_setup_code_is_taken_however_it_is_typed() {
        let expected = code().fingerprint();
        for typed in [
            WRITTEN,
            "0123456789azyxwv",
            " 0123 4567\n89az yxwv ",
            "oI23\u{2013}4567\u{2011}89AZ\u{2212}YXWV",
            "Ol23-4567-89az-yxwv",
        ] {
            let read = SetupCode::read(typed).unwrap();
            assert_eq!(read.fingerprint(), expected, "{typed:?}");
        }
        for typed in [
            "",
            "0123",
            &WRITTEN[1..],
            "0123-4567-89AZ-YXWV-0",
            "0123-4567-89AZ-YXW!",
            "0123-4567-89AZ-YXWU",
        ] {
            assert!(SetupCode::read(typed).is_none(), "{typed:?}");
        }
        let other = SetupCode::read("0123-4567-89AZ-YXWW").unwrap();
        assert_ne!(other.fingerprint(), expected);
    }
}
