//! Sealed records: what a household writes, for its members alone.
//!
//! There is one record for the household and one for each member. A record is
//! replaced as a whole, with a version one higher, and sealed with the household
//! key. The server sees whose it is, its version, the number of the key and a
//! length in steps of 8 KiB, which does not tell how many parts are inside: that
//! would show whether someone was ever marked as away.
//!
//! Inside are parts, each signed by who wrote it. A device judges a part by the
//! list of members as it was when the part was written, and leaves out what its
//! author was not allowed to write, whatever the server accepted.
//!
//! What this cannot prevent: a signature shows who wrote a part, but not when.
//! The server can give back an older record. Whoever may write a record can put
//! back an older part, or a new one that they date back to a time when they were
//! allowed to write it. With the server's help, someone who lost access can do
//! the same with the keys they still have, and nobody can tell that record from
//! one of that time. `add-offline-sync` notes the versions in the shared list.

use rand_core::CryptoRng;
use serde::{Deserialize, Serialize};

use crate::crypto::{self, Signature};
use crate::household::Rejected;
use crate::keys::{HouseholdKey, KeyRing, MemberSecret};
use crate::roster::Roster;
use crate::{Action, Id, may};

const SEAL_PURPOSE: &str = "ritournelle/v1/record";
const SIGN_PURPOSE: &str = "ritournelle/v1/record-part";

/// The number that the content of a record begins with, and that of each part.
/// What grows takes the next one, so that an older device knows that it is too
/// old and does not write over it.
const FORMAT: u8 = 1;

/// The length of the sealed bytes is a multiple of this. A signed part takes
/// about 3.4 kB, so both parts of a member fit into one step.
pub const STEP: usize = 8 * 1024;

/// The most sealed bytes that a record has.
pub const LARGEST: usize = 4 * STEP;

/// Whose record it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Household,
    Member(Id),
}

/// A record as it is sent and stored. All that the server sees of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SealedRecord {
    pub slot: Slot,
    /// From 1 on, one more each time.
    pub version: u32,
    /// The number of the household key that seals it.
    pub key: u32,
    pub sealed: Vec<u8>,
}

/// What people call a member.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Settings {
    pub time_zone: String,
}

/// The order and the numbers are part of what is stored and signed: never change
/// them, and give a new kind a new format number of the record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) enum Kind {
    Settings = 1,
    Profile = 2,
    Away = 3,
}

/// What a part says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Said {
    Settings(Settings),
    Profile(Profile),
    Away(bool),
}

/// A piece of a record with its author. The order and the types of the fields
/// are part of the form: never change them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Part {
    pub kind: Kind,
    /// The version of the record that it was written for. It stays as it is in
    /// the later ones.
    version: u32,
    by: Id,
    /// The number of the last entry in the list of members when it was written.
    roster: u32,
    /// The very bytes that were signed.
    content: Vec<u8>,
    signature: Signature,
}

/// What is left of a record once everything in it was checked.
#[derive(Debug, Default)]
pub(crate) struct Reading {
    /// What was allowed, one of each kind at most.
    pub parts: Vec<(Part, Said)>,
    /// Whether anything had to be left out, or all of it.
    pub incomplete: bool,
    /// Whether some of that was made by a newer version of these rules.
    pub too_new: bool,
}

/// Why bytes say nothing here.
#[derive(Debug, PartialEq, Eq)]
enum Unread {
    TooNew,
    Broken,
}

impl Slot {
    /// Part of what is sealed and signed: never change it.
    fn to_bytes(self) -> Vec<u8> {
        match self {
            Self::Household => vec![0],
            Self::Member(id) => [&[1][..], id.as_bytes()].concat(),
        }
    }
}

impl SealedRecord {
    pub(crate) fn seal(
        household: Id,
        slot: Slot,
        version: u32,
        key: &HouseholdKey,
        parts: &[Part],
        rng: &mut impl CryptoRng,
    ) -> Self {
        let about = about(household, slot, version, key.number());
        let content = fill(&to_bytes(&parts));
        Self {
            slot,
            version,
            key: key.number(),
            sealed: key.seal(SEAL_PURPOSE, &about, &content, rng),
        }
    }

    /// Whether the sealed bytes have a length that `seal` gives. The server can
    /// tell too.
    pub fn has_a_right_size(&self) -> bool {
        let length = self.sealed.len();
        (STEP..=LARGEST).contains(&length) && length.is_multiple_of(STEP)
    }

    fn open(&self, household: Id, keys: &KeyRing) -> Result<Vec<Part>, Unread> {
        if !self.has_a_right_size() {
            return Err(Unread::Broken);
        }
        let key = keys.get(self.key).ok_or(Unread::Broken)?;
        let about = about(household, self.slot, self.version, self.key);
        let filled = key
            .open(SEAL_PURPOSE, &about, &self.sealed)
            .map_err(|_| Unread::Broken)?;
        from_bytes(unfill(&filled).ok_or(Unread::Broken)?)
    }

    /// What the record says, without what is not allowed. It never fails: a
    /// record that does not open says nothing.
    pub(crate) fn read(&self, roster: &Roster, keys: &KeyRing) -> Reading {
        let mut reading = Reading::default();
        match self.open(roster.household(), keys) {
            Err(why) => reading.leave_out(&why),
            Ok(parts) => {
                for part in parts {
                    match self.judge(&part, roster) {
                        Ok(said) if !reading.has(part.kind) => reading.parts.push((part, said)),
                        Ok(_) => reading.leave_out(&Unread::Broken),
                        Err(why) => reading.leave_out(&why),
                    }
                }
            }
        }
        reading
    }

    /// What a part says, if its author was allowed to write it when they did.
    fn judge(&self, part: &Part, roster: &Roster) -> Result<Said, Unread> {
        let then = roster.at(part.roster).ok_or(Unread::Broken)?;
        // Whoever wrote as of that list had its household key.
        let sound = (1..=self.version).contains(&part.version) && then.key().number <= self.key;
        if !sound {
            return Err(Unread::Broken);
        }
        let action = action(self.slot, part.kind).ok_or(Unread::Broken)?;
        may(part.by, &action, &then.people()).map_err(|_| Unread::Broken)?;
        let author = then.public_of(part.by).ok_or(Unread::Broken)?;
        let message = part.message(roster.household(), self.slot);
        crypto::verify(&author.sign, SIGN_PURPOSE, &message, &part.signature)
            .map_err(|_| Unread::Broken)?;
        Said::from_bytes(part.kind, &part.content)
    }
}

impl Reading {
    fn has(&self, kind: Kind) -> bool {
        self.parts.iter().any(|(part, _)| part.kind == kind)
    }

    fn leave_out(&mut self, why: &Unread) {
        self.incomplete = true;
        self.too_new |= *why == Unread::TooNew;
    }
}

impl Part {
    /// A part for version `version` of a record, as of the present list. Nothing
    /// is checked.
    pub(crate) fn sign(
        said: &Said,
        slot: Slot,
        version: u32,
        by: Id,
        secret: &MemberSecret,
        roster: &Roster,
    ) -> Self {
        let (kind, roster_number, content) = (said.kind(), roster.number(), said.to_bytes());
        let household = roster.household();
        let message = message(household, slot, kind, version, by, roster_number, &content);
        Self {
            kind,
            version,
            by,
            roster: roster_number,
            content,
            signature: secret.signing().sign(SIGN_PURPOSE, &message),
        }
    }

    /// What its author signs.
    fn message(&self, household: Id, slot: Slot) -> Vec<u8> {
        message(
            household,
            slot,
            self.kind,
            self.version,
            self.by,
            self.roster,
            &self.content,
        )
    }
}

impl Said {
    pub(crate) fn kind(&self) -> Kind {
        match self {
            Self::Settings(_) => Kind::Settings,
            Self::Profile(_) => Kind::Profile,
            Self::Away(_) => Kind::Away,
        }
    }

    /// Whether it has the form that screens and other devices rely on.
    pub(crate) fn check(&self) -> Result<(), Rejected> {
        match self {
            Self::Settings(settings) if !can_name_a_time_zone(&settings.time_zone) => {
                Err(Rejected::BadTimeZone)
            }
            Self::Profile(profile) if !can_name_a_member(&profile.name) => Err(Rejected::BadName),
            _ => Ok(()),
        }
    }

    fn to_bytes(&self) -> Vec<u8> {
        match self {
            Self::Settings(settings) => to_bytes(settings),
            Self::Profile(profile) => to_bytes(profile),
            Self::Away(away) => to_bytes(away),
        }
    }

    fn from_bytes(kind: Kind, bytes: &[u8]) -> Result<Self, Unread> {
        let said = match kind {
            Kind::Settings => Self::Settings(from_bytes(bytes)?),
            Kind::Profile => Self::Profile(from_bytes(bytes)?),
            Kind::Away => Self::Away(from_bytes(bytes)?),
        };
        said.check().map_err(|_| Unread::Broken)?;
        Ok(said)
    }
}

/// What has to be allowed for such a part to stand in this record. `None` if it
/// never may.
fn action(slot: Slot, kind: Kind) -> Option<Action> {
    match (slot, kind) {
        (Slot::Household, Kind::Settings) => Some(Action::ChangeTimeZone),
        (Slot::Member(of), Kind::Profile) => Some(Action::ChangeProfile { of }),
        (Slot::Member(of), Kind::Away) => Some(Action::SetAway { of }),
        _ => None,
    }
}

/// Only the form is checked: which time zones exist changes over the years, and
/// every browser keeps its own list.
fn can_name_a_time_zone(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"/_+-".contains(&byte))
}

/// A name stands in other people's screens, so it must show as something, on one
/// line, and leave the text around it alone.
fn can_name_a_member(name: &str) -> bool {
    (1..=50).contains(&name.chars().count())
        && name.trim() == name
        && !name.starts_with(joins_or_shapes)
        && !name.contains(misleads)
}

/// What nobody sees, but emoji and some scripts need: the joiner, and what picks
/// the shape of the character before it. They mean nothing at the start.
fn joins_or_shapes(character: char) -> bool {
    matches!(
        character,
        '\u{200d}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{e0100}'..='\u{e01ef}'
            // For Mongolian.
            | '\u{180b}'..='\u{180d}'
            | '\u{180f}'
    )
}

/// Characters that end the line, turn the direction of the text around them, or
/// that nobody sees. Besides control characters, these are the ones that Unicode
/// calls "default ignorable", without those of `joins_or_shapes`, and a few more:
/// the ends of lines and paragraphs, the marks of annotations and the empty
/// Braille cell. U+200C, which Persian writes inside some names, is one of them.
fn misleads(character: char) -> bool {
    character.is_control()
        || !joins_or_shapes(character)
            && matches!(
                character,
                '\u{ad}'
                    | '\u{34f}'
                    | '\u{61c}'
                    | '\u{115f}'..='\u{1160}'
                    | '\u{17b4}'..='\u{17b5}'
                    | '\u{180e}'
                    | '\u{200b}'..='\u{200f}'
                    | '\u{2028}'..='\u{202e}'
                    | '\u{2060}'..='\u{206f}'
                    | '\u{2800}'
                    | '\u{3164}'
                    | '\u{feff}'
                    | '\u{ffa0}'
                    | '\u{fff0}'..='\u{fffb}'
                    | '\u{1bca0}'..='\u{1bca3}'
                    | '\u{1d173}'..='\u{1d17a}'
                    | '\u{e0000}'..='\u{e0fff}'
            )
}

/// What a record is sealed for. Each piece has one length, and the slot, whose
/// first byte tells its own, comes last.
fn about(household: Id, slot: Slot, version: u32, key: u32) -> Vec<u8> {
    let numbers = [version.to_be_bytes(), key.to_be_bytes()].concat();
    [&household.as_bytes()[..], &numbers, &slot.to_bytes()].concat()
}

/// What the author of a part signs. Each piece has one length, except for the
/// slot, whose first byte tells it, and the content, which comes last: so none
/// runs into the next.
fn message(
    household: Id,
    slot: Slot,
    kind: Kind,
    version: u32,
    by: Id,
    roster: u32,
    content: &[u8],
) -> Vec<u8> {
    [
        &household.as_bytes()[..],
        &slot.to_bytes(),
        &[kind as u8],
        &version.to_be_bytes(),
        by.as_bytes(),
        &roster.to_be_bytes(),
        content,
    ]
    .concat()
}

fn to_bytes(value: &impl Serialize) -> Vec<u8> {
    postcard::to_extend(value, vec![FORMAT]).expect("plain values always have a form")
}

fn from_bytes<'a, T: Serialize + Deserialize<'a>>(bytes: &'a [u8]) -> Result<T, Unread> {
    let rest = match bytes {
        [FORMAT, rest @ ..] => rest,
        [newer, ..] if *newer > FORMAT => return Err(Unread::TooNew),
        _ => return Err(Unread::Broken),
    };
    let value = postcard::from_bytes(rest).map_err(|_| Unread::Broken)?;
    // Refuses bytes left over, and a number written longer than needed.
    if to_bytes(&value) != bytes {
        return Err(Unread::Broken);
    }
    Ok(value)
}

/// The bytes that say how long the content is.
const LENGTH: usize = 8;

/// Fills the content up, so that its length says nothing once it is sealed: the
/// length first, then the content, then zeros. The sealed bytes, with what
/// sealing adds, are then as long as a number of steps.
fn fill(content: &[u8]) -> Vec<u8> {
    let steps = crypto::sealed_length(LENGTH + content.len()).div_ceil(STEP);
    let length = (content.len() as u64).to_be_bytes();
    let mut filled = [&length[..], content].concat();
    filled.resize(steps * STEP - crypto::sealed_length(0), 0);
    filled
}

/// The content of what `fill` made, and of nothing else: whatever stands where
/// the zeros belong is refused.
fn unfill(filled: &[u8]) -> Option<&[u8]> {
    let (length, rest) = filled.split_first_chunk::<LENGTH>()?;
    let length = usize::try_from(u64::from_be_bytes(*length)).ok()?;
    let content = rest.get(..length)?;
    (fill(content) == filled).then_some(content)
}

#[cfg(test)]
pub(crate) mod tests;
