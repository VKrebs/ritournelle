//! The form of what is signed, sealed inside a record, or sent: a format number, then
//! the value as `postcard` writes it. Each kind has a number of its own, which the
//! caller gives.
//!
//! A value has one form only. Two forms of one entry would have two fingerprints, and
//! what is hidden behind a value would be signed without anybody seeing it.

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

/// Why bytes are not read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NotRead {
    /// Their number is a later one. Nothing else of them was looked at.
    TooNew,
    Broken,
}

pub(crate) fn write(format: u8, value: &impl Serialize) -> Vec<u8> {
    postcard::to_extend(value, vec![format]).expect("plain values always have a form")
}

/// Reads what `write` made, and nothing else.
pub(crate) fn read<'a, T>(format: u8, bytes: &'a [u8]) -> Result<T, NotRead>
where
    T: Serialize + Deserialize<'a>,
{
    let rest = without_number(format, bytes)?;
    let value = postcard::from_bytes(rest).map_err(|_| NotRead::Broken)?;
    // Refuses bytes left over, and a number written longer than needed.
    if write(format, &value) != bytes {
        return Err(NotRead::Broken);
    }
    Ok(value)
}

/// What follows the format number, if it is this one.
pub(crate) fn without_number(format: u8, bytes: &[u8]) -> Result<&[u8], NotRead> {
    let (number, rest) = bytes.split_first().ok_or(NotRead::Broken)?;
    match (*number).cmp(&format) {
        Ordering::Greater => Err(NotRead::TooNew),
        Ordering::Less => Err(NotRead::Broken),
        Ordering::Equal => Ok(rest),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Pair = (u32, Vec<u8>);

    #[test]
    fn a_value_has_one_form() {
        let pair: Pair = (300, vec![7]);
        let bytes = write(3, &pair);
        assert_eq!(bytes, [3, 0xac, 0x02, 1, 7]);
        assert_eq!(read(3, &bytes), Ok(pair));

        let refused = |bytes: &[u8], why| assert_eq!(read::<Pair>(3, bytes), Err(why));
        for length in 0..bytes.len() {
            refused(&bytes[..length], NotRead::Broken);
        }
        refused(&[&bytes[..], &[0]].concat(), NotRead::Broken);
        // A number written longer than needed.
        refused(&[3, 0x81, 0, 1, 7], NotRead::Broken);
        for format in [0, 2] {
            refused(&[&[format], &bytes[1..]].concat(), NotRead::Broken);
        }
        // Whatever follows, as it cannot be known.
        for newer in [&[4][..], &[255, 9, 9]] {
            refused(newer, NotRead::TooNew);
        }
    }
}
