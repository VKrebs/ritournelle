//! Password, passkey and recovery code, and what they lock.
//!
//! A member's secret is stored on the server, locked once for each means of
//! unlocking that the member has. The key to each lock is made on the device
//! and never leaves it.

use std::fmt;
use std::str::FromStr;

use rand_core::CryptoRng;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use zeroize::Zeroizing;

use crate::Id;
use crate::crypto::{self, Secret, Unreadable};
use crate::keys::MemberSecret;
use crate::names::{joins_or_shapes, misleads};

const SALT_PURPOSE: &str = "ritournelle/v1/password-salt";
// Two purposes for one password, so that neither value leads to the other.
const PROOF_PURPOSE: &str = "ritournelle/v1/password-proof";
const PASSWORD_PURPOSE: &str = "ritournelle/v1/password-unlock";
const PASSKEY_PURPOSE: &str = "ritournelle/v1/passkey-unlock";
const RECOVERY_PURPOSE: &str = "ritournelle/v1/recovery-unlock";
#[cfg(any(test, feature = "server"))]
const NOBODY_PURPOSE: &str = "ritournelle/v1/work-for-nobody";
const LOCK_PURPOSE: &str = "ritournelle/v1/bundle-lock";

// The least work that a password may take, which new locks ask for, and the
// most, four times each, so that no server can freeze a device.
const LEAST_MEMORY_KIB: u32 = 65536;
const LEAST_PASSES: u32 = 3;
const MOST_MEMORY_KIB: u32 = 4 * LEAST_MEMORY_KIB;
const MOST_PASSES: u32 = 4 * LEAST_PASSES;

/// The household, the member, the secret, the anchor, and the number and the
/// fingerprint of the place, one after the other.
pub(crate) const CONTENT: usize = 16 + 16 + 32 + 32 + 4 + 32;

/// The length of what `lock` gives.
pub const LOCK: usize = crypto::sealed_length(CONTENT);

/// The characters of a recovery code, 5 bits each: no I, L, O or U.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// The characters that hold the 128 random bits, and 2 bits that are zero.
const DATA: usize = 26;

/// All the characters of a code: the last 2 check the others.
const SYMBOLS: usize = DATA + 2;

/// The fingerprint of the first change in the list of members, which tells one
/// household's list from any other. Anyone may see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Anchor(pub [u8; 32]);

/// The last entry of the list of members that someone knew when they made something.
/// The number alone would not tell one list from another: a dishonest server can keep
/// two devices on two lists that are equally long.
///
/// The form is part of what is signed and sealed: never change it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub number: u32,
    /// Of that entry. Each entry names the one before it, so this stands for all of
    /// them up to there.
    pub fingerprint: [u8; 32],
}

/// What a member needs on a new device, and what each means of unlocking locks.
#[derive(Debug)]
pub struct Bundle {
    pub household: Id,
    pub member: Id,
    pub secret: MemberSecret,
    pub anchor: Anchor,
    /// The last entry that was known when this was made. The new device takes no list
    /// without it, such as one from before a removal. It is only as recent as that:
    /// what a password, a passkey or a recovery code locks says nothing of what came
    /// later, until it is locked again.
    pub since: Place,
}

/// What someone types to say who they are, in the one form that it has: it goes into
/// the salt of their password, so another spelling would not open.
///
/// This is how what someone typed is brought to that form, on every side:
///
/// 1. NFKC.
/// 2. Small letters.
/// 3. `ı` becomes `i`, U+0307 (a dot above) right after an `i` goes, and both joiners
///    (U+200C and U+200D) and every character that picks a shape go
///    (`joins_or_shapes`).
/// 4. NFKC again.
///
/// A Turkish keyboard or phone writes `I` and `i` in ways that would otherwise be
/// other names, and nobody sees the joiners.
///
/// The page does all of it. `parse` refuses what steps 2 and 3 leave nowhere. NFKC
/// takes tables that a browser has already, and that would make its program larger: so
/// only the server checks that too.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct UserName(String);

/// A text that cannot be a user name, or is not in its settled form.
#[derive(Debug, PartialEq, Eq)]
pub struct NotAUserName;

/// The most characters of a user name.
const LONGEST_USER_NAME: usize = 64;

/// How hard a password is to try. It is kept with the lock and is not secret:
/// its three fields are sent as they are. Their order and types are part of the
/// messages in `wire`: never change them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Work {
    pub memory_kib: u32,
    pub passes: u32,
    /// `from_password` adds the user name to it.
    pub salt: [u8; 16],
}

/// Work that this device does not do for a password.
#[derive(Debug, PartialEq, Eq)]
pub enum WeakWork {
    /// So little that the password could be guessed from the proof.
    TooLittle,
    /// More than any lock asks for, or than this device has memory for.
    TooMuch,
}

/// What shows the server that someone knows the password. Sent to it, and
/// useless for unlocking.
pub struct Proof(Secret);

/// What opens a lock. It never leaves the device, and cannot be read.
pub struct UnlockKey(Secret);

/// 128 random bits that a member writes down, to unlock when all else is lost.
pub struct RecoveryCode(Zeroizing<[u8; 16]>);

/// A text that is not a recovery code, such as one with a typing mistake.
#[derive(Debug, PartialEq, Eq)]
pub struct NotARecoveryCode;

/// The ways to unlock. Each has a lock of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Means {
    Password = 1,
    Passkey = 2,
    Recovery = 3,
}

impl UserName {
    /// Any alphabet, without white space and without what misleads. Of the signs of
    /// ASCII only `.`, `_` and `-`, and at least one letter or digit.
    pub fn parse(text: &str) -> Result<Self, NotAUserName> {
        let unfit = |character: char| {
            character == 'ı'
                || character.is_whitespace()
                || joins_or_shapes(character)
                || misleads(character)
                || character.is_ascii_punctuation() && !"._-".contains(character)
        };
        let sound = text.chars().count() <= LONGEST_USER_NAME
            && text.contains(char::is_alphanumeric)
            && !text.contains(unfit)
            && !text.contains("i\u{307}")
            // One by one, as `str::to_lowercase` would add 3 kB to the browser's program.
            && text.chars().all(|c| c.to_lowercase().eq([c]));
        sound.then(|| Self(text.to_owned())).ok_or(NotAUserName)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for UserName {
    /// Only what `parse` takes, so that a message with another is not read.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = <&str>::deserialize(deserializer)?;
        Self::parse(text).map_err(|_| de::Error::custom("not a user name"))
    }
}

impl Work {
    /// The work for a new lock, with a salt of its own.
    pub fn new(rng: &mut impl CryptoRng) -> Self {
        let mut salt = [0; 16];
        rng.fill_bytes(&mut salt);
        Self::with_salt(salt)
    }

    /// What the server tells of a user name that nobody has, so that it looks like one
    /// that someone has: as much work as `new` asks for, and a salt that is the same
    /// each time. Only who knows the `secret` of the server can tell it from a random
    /// one. The secret first gives a key for this use alone, and that one the salt, so
    /// that neither leads back to it.
    ///
    /// This holds as long as every account has the work of `new`. If that ever changes,
    /// the work of an older account shows that someone has its name, until its password
    /// is set again.
    #[cfg(any(test, feature = "server"))]
    pub fn for_nobody(user_name: &UserName, secret: &Secret) -> Self {
        let named = secret.derive(NOBODY_PURPOSE).derive(user_name.as_str());
        let mut salt = [0; 16];
        salt.copy_from_slice(&named.expose()[..16]);
        Self::with_salt(salt)
    }

    /// The work that is asked for today.
    fn with_salt(salt: [u8; 16]) -> Self {
        Self {
            memory_kib: LEAST_MEMORY_KIB,
            passes: LEAST_PASSES,
            salt,
        }
    }

    /// Whether it is as much as `new` asks for today. With another, the server would take
    /// a password from an app that was changed, or is older or newer than itself.
    pub(crate) fn is_for_a_new_lock(&self) -> bool {
        (self.memory_kib, self.passes) == (LEAST_MEMORY_KIB, LEAST_PASSES)
    }

    fn check(&self) -> Result<(), WeakWork> {
        if self.memory_kib < LEAST_MEMORY_KIB || self.passes < LEAST_PASSES {
            return Err(WeakWork::TooLittle);
        }
        if self.memory_kib > MOST_MEMORY_KIB || self.passes > MOST_PASSES {
            return Err(WeakWork::TooMuch);
        }
        Ok(())
    }
}

impl Bundle {
    /// The bytes to seal or lock for those who may have the member's secret, in
    /// a place that is wiped. Never to log, store as they are or compare.
    pub(crate) fn to_bytes(&self) -> Zeroizing<Vec<u8>> {
        Zeroizing::new(
            [
                &self.household.as_bytes()[..],
                self.member.as_bytes(),
                self.secret.to_bytes(),
                &self.anchor.0,
                &self.since.number.to_be_bytes(),
                &self.since.fingerprint,
            ]
            .concat(),
        )
    }

    /// Reads the bundle out of what was opened. Whose it says it is, the caller
    /// must check.
    pub(crate) fn from_slice(bytes: &[u8]) -> Result<Self, Unreadable> {
        if bytes.len() != CONTENT {
            return Err(Unreadable);
        }
        let (household, rest) = bytes.split_at(16);
        let (member, rest) = rest.split_at(16);
        let (secret, rest) = rest.split_at(32);
        let (anchor, rest) = rest.split_at(32);
        let (number, fingerprint) = rest.split_at(4);
        Ok(Self {
            household: Id::from_bytes(household.try_into().map_err(|_| Unreadable)?),
            member: Id::from_bytes(member.try_into().map_err(|_| Unreadable)?),
            secret: MemberSecret::from_slice(secret)?,
            anchor: Anchor(anchor.try_into().map_err(|_| Unreadable)?),
            since: Place {
                number: u32::from_be_bytes(number.try_into().map_err(|_| Unreadable)?),
                fingerprint: fingerprint.try_into().map_err(|_| Unreadable)?,
            },
        })
    }
}

impl Proof {
    /// To send to the server. Never to log, store as they are or compare.
    pub fn as_bytes(&self) -> &[u8; 32] {
        self.0.expose()
    }

    /// Another one, for a message that is made again.
    pub(crate) fn copy(&self) -> Self {
        Self(Secret::from_bytes(*self.0.expose()))
    }
}

/// In a message, its 32 bytes as they are.
impl Serialize for Proof {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.as_bytes().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Proof {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <[u8; 32]>::deserialize(deserializer).map(|bytes| Self(Secret::from_bytes(bytes)))
    }
}

/// What a password gives: the proof for the server, and the key that stays.
///
/// The password is taken as it is: the page writes accents one way (NFC) before
/// calling, or the same password typed on another keyboard would not open.
/// Wiping the text of the password is up to the caller.
///
/// The user name goes into the salt, so that a server which gives everyone the
/// same salt cannot see who has the same password, nor make one table for all
/// of them. It must be what the person typed, brought to its form on the device,
/// and never a spelling that the server gives back: a server could otherwise give
/// two members one name. A new user name therefore needs the password again, and a
/// new lock.
///
/// The server's address is left out, as a household may reach its server at
/// two. So a dishonest server that asks with the salt of another can pass the
/// proof on to that one, if the person has the same user name and password
/// there.
///
/// `work` may come from the server, so it is checked first. Its lower limit is
/// all that is promised against guessing, as a server can always ask for that.
pub fn from_password(
    user_name: &UserName,
    password: &str,
    work: &Work,
) -> Result<(Proof, UnlockKey), WeakWork> {
    work.check()?;
    stretched(user_name, password, work)
}

/// `from_password` with any work, so that tests are fast.
#[cfg(test)]
pub(crate) fn from_password_for_tests(
    user_name: &UserName,
    password: &str,
    work: &Work,
) -> Result<(Proof, UnlockKey), WeakWork> {
    stretched(user_name, password, work)
}

fn stretched(
    user_name: &UserName,
    password: &str,
    work: &Work,
) -> Result<(Proof, UnlockKey), WeakWork> {
    // Within the limits, only a lack of memory is left to refuse.
    let secret = crypto::stretch(
        password.as_bytes(),
        &salt_of(user_name, &work.salt),
        work.memory_kib,
        work.passes,
    )
    .map_err(|_| WeakWork::TooMuch)?;
    Ok((
        Proof(secret.derive(PROOF_PURPOSE)),
        UnlockKey(secret.derive(PASSWORD_PURPOSE)),
    ))
}

/// The salt for one user. The given salt has one length and comes first, so
/// that it cannot run into the name.
fn salt_of(user_name: &UserName, given: &[u8; 16]) -> [u8; 16] {
    let named = [&given[..], user_name.0.as_bytes()].concat();
    let mut salt = [0; 16];
    salt.copy_from_slice(&crypto::fingerprint(SALT_PURPOSE, &named)[..16]);
    salt
}

/// The key from what a passkey's PRF extension gives.
pub fn from_passkey(prf: &[u8; 32]) -> UnlockKey {
    UnlockKey(Secret::from_bytes(*prf).derive(PASSKEY_PURPOSE))
}

impl RecoveryCode {
    pub fn random(rng: &mut impl CryptoRng) -> Self {
        let mut bits = Zeroizing::new([0; 16]);
        rng.fill_bytes(bits.as_mut_slice());
        Self(bits)
    }

    pub fn unlock_key(&self) -> UnlockKey {
        UnlockKey(Secret::from_short(&self.0, RECOVERY_PURPOSE))
    }
}

/// 28 characters in 7 groups of 4. Wiping the text is up to the caller.
impl fmt::Display for RecoveryCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (place, symbol) in symbols(&self.0).iter().enumerate() {
            if place > 0 && place.is_multiple_of(4) {
                f.write_str("-")?;
            }
            write!(f, "{}", char::from(ALPHABET[usize::from(*symbol)]))?;
        }
        Ok(())
    }
}

impl FromStr for RecoveryCode {
    type Err = NotARecoveryCode;

    /// Letters of either case, with any spaces, line ends and dashes anywhere, as
    /// pasted or changed by a keyboard. The letters
    /// that a code never holds are read as the digits they look like: O as 0,
    /// I and L as 1.
    fn from_str(text: &str) -> Result<Self, NotARecoveryCode> {
        let mut typed = Zeroizing::new([0; SYMBOLS]);
        let mut count = 0;
        for character in text.chars().filter(|c| !separates(*c)) {
            let place = typed.get_mut(count).ok_or(NotARecoveryCode)?;
            *place = value(character)?;
            count += 1;
        }
        if count != SYMBOLS {
            return Err(NotARecoveryCode);
        }
        from_symbols(&typed)
    }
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

fn value(character: char) -> Result<u8, NotARecoveryCode> {
    let character = match character.to_ascii_uppercase() {
        'O' => '0',
        'I' | 'L' => '1',
        other => other,
    };
    (0..32)
        .zip(ALPHABET)
        .find(|(_, letter)| char::from(**letter) == character)
        .map(|(value, _)| value)
        .ok_or(NotARecoveryCode)
}

/// The value of each character of a code: the bits from the highest on, 5 at a
/// time, then the check.
fn symbols(bits: &[u8; 16]) -> Zeroizing<[u8; SYMBOLS]> {
    let mut symbols = Zeroizing::new([0; SYMBOLS]);
    for place in 0..8 * bits.len() {
        let bit = (bits[place / 8] >> (7 - place % 8)) & 1;
        symbols[place / 5] |= bit << (4 - place % 5);
    }
    let check = check(&symbols[..DATA]);
    symbols[DATA..].copy_from_slice(&check);
    symbols
}

/// The code with these characters, if they are exactly how it is written: that
/// refuses both a check that does not fit and spare bits that are not zero.
fn from_symbols(typed: &[u8; SYMBOLS]) -> Result<RecoveryCode, NotARecoveryCode> {
    let mut bits = Zeroizing::new([0; 16]);
    for place in 0..8 * bits.len() {
        let bit = (typed[place / 5] >> (4 - place % 5)) & 1;
        bits[place / 8] |= bit << (7 - place % 8);
    }
    let written = symbols(&bits);
    let differences = written
        .iter()
        .zip(typed)
        .fold(0, |all, (a, b)| all | (a ^ b));
    if differences != 0 {
        return Err(NotARecoveryCode);
    }
    Ok(RecoveryCode(bits))
}

/// Two check characters: a Reed-Solomon code over the 32 values of a character,
/// which notices any one or two wrong characters, and so any two swapped. A
/// fingerprint would miss some of these. It finds typing mistakes and protects
/// nothing.
fn check(data: &[u8]) -> [u8; 2] {
    // The remainder of the data divided by (x - 1)(x - 2), which is
    // x^2 + 3x + 2 where adding is XOR.
    data.iter().fold([0, 0], |[high, low], symbol| {
        let feedback = symbol ^ high;
        let twice = times_two(feedback);
        [low ^ twice ^ feedback, twice]
    })
}

/// Twice a value, in the field of 32 values that x^5 + x^2 + 1 makes. Without a
/// branch, as the value is part of a secret.
fn times_two(value: u8) -> u8 {
    ((value << 1) & 0b1_1111) ^ (0b101 * (value >> 4))
}

/// Locks a bundle with the key of one means, for this household and member.
///
/// A new lock does not undo an old one: a kept copy of a lock opens for ever
/// with its old password or code, and the secret inside still opens what was
/// written until then. New keys (`RenewKeys`, a change of the list of members)
/// protect only what is written afterwards.
pub fn lock(bundle: &Bundle, means: Means, key: &UnlockKey, rng: &mut impl CryptoRng) -> Vec<u8> {
    let content = bundle.to_bytes();
    let about = about(bundle.household, bundle.member, means);
    crypto::seal(&key.0, LOCK_PURPOSE, &about, &content, rng)
}

/// Whether this has the format and the length of what `lock` gives. More the server
/// cannot see.
pub fn looks_like_a_lock(locked: &[u8]) -> bool {
    locked.len() == LOCK && locked.first() == Some(&crypto::FORMAT)
}

/// Opens what `lock` made. `household` and `member` are what the server says
/// they are, and the bundle inside must say the same.
pub fn unlock(
    household: Id,
    member: Id,
    means: Means,
    key: &UnlockKey,
    locked: &[u8],
) -> Result<Bundle, Unreadable> {
    let about = about(household, member, means);
    let content = crypto::open(&key.0, LOCK_PURPOSE, &about, locked)?;
    let bundle = Bundle::from_slice(&content)?;
    if bundle.household != household || bundle.member != member {
        return Err(Unreadable);
    }
    Ok(bundle)
}

/// What a lock belongs to. Each part has one length, so that none runs into the
/// next.
fn about(household: Id, member: Id, means: Means) -> Vec<u8> {
    [&household.as_bytes()[..], member.as_bytes(), &[means as u8]].concat()
}

impl fmt::Debug for Proof {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Proof")
    }
}

impl fmt::Debug for UnlockKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("UnlockKey")
    }
}

impl fmt::Debug for RecoveryCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RecoveryCode")
    }
}

#[cfg(test)]
mod tests;
