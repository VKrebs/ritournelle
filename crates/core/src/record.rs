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
//! What the server learns all the same: a manager may write only the absence of
//! someone else who has a login. When it sees a manager replace the record of such
//! a member, it can infer that this is what changed.
//!
//! What this cannot prevent: a signature shows who wrote a part, but not when.
//!
//! - The server can give back an older record.
//! - Whoever may write a record can drop a part that someone else wrote, or put
//!   back an older one. With the server's help, so can anyone who has the household
//!   key, as long as the newest part stays.
//! - With the server's help, someone can date a new part back to a time when they
//!   were allowed to write it, and nobody can tell it from one of that time. That
//!   goes for someone who lost access, with the keys they still have, and for a
//!   manager who was made a plain member.
//!
//! `add-offline-sync` notes the versions in the shared list. For names there is a
//! stricter rule already: whoever has a login, or had one when they were removed,
//! has only the name that they wrote themself.

use rand_core::CryptoRng;
use serde::{Deserialize, Serialize};

use crate::crypto::{self, Signature};
use crate::household::Rejected;
use crate::keys::{HouseholdKey, KeyRing, MemberSecret};
use crate::roster::{Refused, Roster};
use crate::unlock::Place;
use crate::{Action, Id, may};

const SEAL_PURPOSE: &str = "ritournelle/v1/record";
const SIGN_PURPOSE: &str = "ritournelle/v1/record-part";

/// The number that the content of a record begins with, and that of each part.
/// What grows takes the next one, so that an older device knows that it is too
/// old, and does not write over it without a word.
///
/// The rules for names and time zones are part of it: see `can_name_a_member`.
const FORMAT: u8 = 1;

/// The length of the sealed bytes is a multiple of this. A signed part takes
/// about 3.4 kB, so both parts of a member fit into one step.
pub const STEP: usize = 8 * 1024;

/// The most sealed bytes that a record has.
pub const LARGEST: usize = 4 * STEP;

/// Whose record it is. The order is part of the messages in `wire`: never change
/// it, nor that of the fields of a `SealedRecord`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Slot {
    Household,
    Member(Id),
}

/// A record as it is sent and stored. All that the server sees of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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

/// The numbers are stored and signed: never change them. A new kind takes the
/// next one, and an older device leaves out that part alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    /// The number of a `Kind`, or of one that is not known here yet.
    pub kind: u8,
    /// The version of the record that it was written for. It stays as it is in
    /// the later ones.
    version: u32,
    by: Id,
    /// The last entry in the list of members that its author knew.
    roster: Place,
    /// The very bytes that were signed.
    content: Vec<u8>,
    signature: Signature,
}

/// What is left of a record once everything in it was checked.
#[derive(Debug, Default)]
pub(crate) struct Reading {
    /// What was allowed, one of each kind at most.
    pub parts: Vec<(Part, Said)>,
    /// Why something is not taken over: the number of the kind of a part, or
    /// `None` for the record itself.
    pub faults: Vec<(Option<u8>, Unread)>,
}

/// Why a record, or something in it, is not taken over. Where there are several
/// reasons, the first of these is told: a sign of a dishonest server comes before
/// all, and what the device lacks before what others did wrong, as it can be put
/// right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Unread {
    /// The member named here signed a part of it as of another list of members than the
    /// one here. Either a dishonest server shows people different lists, or that
    /// member's app says something false: a member can cause this alone. So a page
    /// names them, for the others to compare what they see, and does not stop for it.
    ///
    /// Without a name, the record itself says that it is sealed with a key which the
    /// list does not announce. No honest server takes such a one, and no member can
    /// cause it alone.
    OtherList(Option<Id>),
    /// This device does not have the household key that seals it.
    MissingKey,
    /// It names a later list of members than the one here, which was not given with
    /// it. Once the device has fetched everything it is another reason, or none.
    OlderList,
    /// It was made by a newer version of these rules.
    TooNew,
    /// It is damaged, false, or was not allowed.
    Broken,
    /// There is none, though the list says that there should be: of a present member,
    /// or of the household. It was never written, or the server holds it back.
    ///
    /// Which of the two cannot be told here. A device has to remember the records that
    /// it saw, by their versions. If it knew this one, writing a first one again would
    /// lose what others wrote: it asks the person before, as for `Present::Replace`.
    Missing,
}

/// Whether the list of members and the records are of one moment, as in
/// `Everything`. Then no honest record names a later list. Today they always are:
/// `Apart` is for `add-offline-sync`, where a device has records that came after its
/// list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Given {
    Together,
    Apart,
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

    /// Whether `by` may put it in the place of the record with version `present`, as
    /// far as the server can tell. It does not see what is inside: a manager may only
    /// write whether someone else with a login is away, and the devices check that.
    pub fn check(&self, by: Id, present: Option<u32>, roster: &Roster) -> Result<(), Refused> {
        let action = match self.slot {
            Slot::Household => Action::ChangeTimeZone,
            // The most that anyone but the member may change there.
            Slot::Member(of) => Action::SetAway { of },
        };
        may(by, &action, &roster.people()).map_err(Refused::NotAllowed)?;
        self.check_follows(present, roster)
    }

    /// Whether it can take the place of the record with version `present`. It has to
    /// be the next version, so that nobody writes over what they have not seen, or uses
    /// up the versions, and sealed with the household key that the list announces.
    pub(crate) fn check_follows(
        &self,
        present: Option<u32>,
        roster: &Roster,
    ) -> Result<(), Refused> {
        if !self.has_a_right_size() {
            return Err(Refused::Broken);
        }
        let next = present.map_or(Some(1), |version| version.checked_add(1));
        if Some(self.version) != next || self.key != roster.key().number {
            return Err(Refused::OutOfDate);
        }
        Ok(())
    }

    fn open(&self, household: Id, keys: &KeyRing) -> Result<Vec<Part>, Unread> {
        if !self.has_a_right_size() {
            return Err(Unread::Broken);
        }
        let key = keys.get(self.key).ok_or(match self.key {
            0 => Unread::Broken,
            _ => Unread::MissingKey,
        })?;
        let about = about(household, self.slot, self.version, self.key);
        let filled = key
            .open(SEAL_PURPOSE, &about, &self.sealed)
            .map_err(|_| Unread::Broken)?;
        from_bytes(unfill(&filled).ok_or(Unread::Broken)?)
    }

    /// What the record says, without what is not allowed. It never fails: a
    /// record that does not open says nothing.
    pub(crate) fn read(&self, roster: &Roster, keys: &KeyRing, given: Given) -> Reading {
        let mut reading = Reading::default();
        let parts = match self.open(roster.household(), keys) {
            Ok(parts) => parts,
            Err(why) => {
                let newer = why == Unread::MissingKey && self.key > roster.key().number;
                let why = match given {
                    _ if !newer => why,
                    Given::Apart => Unread::OlderList,
                    // An honest server takes a record only with the key of its list.
                    Given::Together => Unread::OtherList(None),
                };
                reading.faults.push((None, why));
                return reading;
            }
        };
        // Whoever has the household key can seal a record again, with older parts or
        // none, as any version. An honest change adds a part for just that version,
        // so without one nobody answers for the record. Only a part counts whose
        // signature fits the list here.
        let mut answered_for = false;
        for part in parts {
            let judged = self.judge(&part, roster, given);
            let signed = matches!(judged, Ok(_) | Err(Unread::TooNew));
            answered_for |= part.version == self.version && signed;
            match judged {
                Ok(said) if self.still_counts(&part, roster) && !reading.has(part.kind) => {
                    reading.parts.push((part, said));
                }
                Ok(_) => reading.faults.push((Some(part.kind), Unread::Broken)),
                Err(why) => reading.faults.push((Some(part.kind), why)),
            }
        }
        if !answered_for {
            reading.faults.push((None, Unread::Broken));
        }
        reading
    }

    /// What a part says, if its author was allowed to write it when they did.
    fn judge(&self, part: &Part, roster: &Roster, given: Given) -> Result<Said, Unread> {
        if !roster.holds(&part.roster) {
            return Err(self.judge_of_another_list(part, roster, given));
        }
        let then = roster.at(part.roster.number).ok_or(Unread::Broken)?;
        // Whoever wrote as of that list had its household key.
        let sound = (1..=self.version).contains(&part.version) && then.key().number <= self.key;
        if !sound {
            return Err(Unread::Broken);
        }
        let kind = Kind::of(part.kind);
        if let Some(kind) = kind {
            let action = action(self.slot, kind).ok_or(Unread::Broken)?;
            may(part.by, &action, &then.people()).map_err(|_| Unread::Broken)?;
        }
        let author = then.public_of(part.by).ok_or(Unread::Broken)?;
        let message = part.message(roster.household(), self.slot);
        crypto::verify(&author.sign, SIGN_PURPOSE, &message, &part.signature)
            .map_err(|_| Unread::Broken)?;
        // Who may write an unknown kind is not known here either.
        Said::from_bytes(kind.ok_or(Unread::TooNew)?, &part.content)
    }

    /// What to say of a part that names an entry which is not in the list here. Anyone
    /// who has the household key could make it, so only one that its author signed says
    /// something about the list, by any keys that they are known to have had.
    fn judge_of_another_list(&self, part: &Part, roster: &Roster, given: Given) -> Unread {
        if given == Given::Apart && part.roster.number > roster.number() {
            return Unread::OlderList;
        }
        let message = part.message(roster.household(), self.slot);
        let mut known = roster.every_public_of(part.by);
        let signed = known.any(|public| {
            crypto::verify(&public.sign, SIGN_PURPOSE, &message, &part.signature).is_ok()
        });
        if signed && part.roster.number > 0 {
            Unread::OtherList(Some(part.by))
        } else {
            Unread::Broken
        }
    }

    /// Whether a part that was allowed is still worth something. A name that
    /// someone else gave is not, once the member has a login: it could be new and
    /// dated back to before. Whoever joins writes their own.
    fn still_counts(&self, part: &Part, roster: &Roster) -> bool {
        match self.slot {
            Slot::Member(of) if part.kind == Kind::Profile as u8 && part.by != of => {
                roster.last_of(of).is_some_and(|member| !member.login)
            }
            _ => true,
        }
    }
}

impl Reading {
    /// Why a change of this kind would lose something if it were written over the
    /// record. A part of the same kind that is worth nothing is no loss.
    pub(crate) fn loss(&self, kind: Kind) -> Option<Unread> {
        let replaced = (Some(kind as u8), Unread::Broken);
        let lost = self.faults.iter().filter(|fault| **fault != replaced);
        lost.map(|(_, why)| *why).min()
    }

    fn has(&self, kind: u8) -> bool {
        self.parts.iter().any(|(part, _)| part.kind == kind)
    }

    /// The reason to tell, if anything is wrong.
    pub(crate) fn fault(&self) -> Option<Unread> {
        self.faults.iter().map(|(_, why)| *why).min()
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
        let (kind, place, content) = (said.kind() as u8, roster.place(), said.to_bytes());
        let household = roster.household();
        let message = message(household, slot, kind, version, by, &place, &content);
        Self {
            kind,
            version,
            by,
            roster: place,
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
            &self.roster,
            &self.content,
        )
    }
}

impl Kind {
    fn of(number: u8) -> Option<Self> {
        let known = [Self::Settings, Self::Profile, Self::Away];
        known.into_iter().find(|kind| *kind as u8 == number)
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
/// every browser keeps its own list. Part of format 1, as `can_name_a_member`.
fn can_name_a_time_zone(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"/_+-".contains(&byte))
}

/// A name stands in other people's screens, so it must show as something, on one
/// line, and leave the text around it alone. That two names look alike is for the
/// screens to show.
///
/// This is part of format 1. A device that refused a name which another one took would
/// show someone without a name, and one that takes more would write what others refuse:
/// so it changes only with a new number for the part. A newer Unicode changes nothing
/// here, as the characters are listed below. Only `is_whitespace` and `is_control` come
/// with the compiler, and Unicode has promised to keep the second.
fn can_name_a_member(name: &str) -> bool {
    let end = name.trim_end_matches(picks_a_shape);
    // The name as it is seen.
    let seen: Vec<char> = name.chars().filter(|c| !joins_or_shapes(*c)).collect();
    (1..=50).contains(&name.chars().count())
        && !name.contains(misleads)
        && !name.starts_with(|first| joins_or_shapes(first) || is_a_mark(first))
        && !name.starts_with(char::is_whitespace)
        && !end.ends_with(|last: char| joins(last) || last.is_whitespace())
        && !seen
            .windows(2)
            .any(|two| two.iter().all(|c| c.is_whitespace()))
        && !seen
            .windows(MOST_MARKS + 1)
            .any(|run| run.iter().all(|c| is_a_mark(*c)))
}

/// The most marks that a letter carries. More of them make towers that cover the
/// lines around the name.
const MOST_MARKS: usize = 4;

/// Marks that stand on the letter before them, in the ranges that many scripts
/// share.
fn is_a_mark(character: char) -> bool {
    matches!(
        character,
        '\u{300}'..='\u{36f}'
            | '\u{1ab0}'..='\u{1aff}'
            | '\u{1dc0}'..='\u{1dff}'
            | '\u{20d0}'..='\u{20ff}'
            | '\u{fe20}'..='\u{fe2f}'
    )
}

/// What nobody sees, but emoji and some scripts need between or after other
/// characters.
fn joins_or_shapes(character: char) -> bool {
    joins(character) || picks_a_shape(character)
}

/// Keeps two characters apart, as Persian does inside some names, or joins them.
fn joins(character: char) -> bool {
    matches!(character, '\u{200c}' | '\u{200d}')
}

/// Picks the shape of the character before it.
fn picks_a_shape(character: char) -> bool {
    matches!(
        character,
        '\u{fe00}'..='\u{fe0f}'
            | '\u{e0100}'..='\u{e01ef}'
            // For Mongolian.
            | '\u{180b}'..='\u{180d}'
            | '\u{180f}'
    )
}

/// Characters that end the line, turn the direction of the text around them, that
/// nobody sees, or that stand for nothing. Besides control characters, these are
/// the ones that Unicode calls "default ignorable", without those of
/// `joins_or_shapes`, and a few more: the ends of lines and paragraphs, the marks
/// of annotations, what stands for an object, the empty Braille cell and note
/// head, what arranges hieroglyphs, and the characters that Unicode leaves to
/// private use or to nobody.
fn misleads(character: char) -> bool {
    character.is_control()
        || u32::from(character) & 0xfffe == 0xfffe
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
                    | '\u{e000}'..='\u{f8ff}'
                    | '\u{fdd0}'..='\u{fdef}'
                    | '\u{feff}'
                    | '\u{ffa0}'
                    | '\u{fff0}'..='\u{fffc}'
                    | '\u{13430}'..='\u{1345f}'
                    | '\u{1bca0}'..='\u{1bca3}'
                    | '\u{1d159}'
                    | '\u{1d173}'..='\u{1d17a}'
                    | '\u{e0000}'..='\u{e0fff}'
                    | '\u{f0000}'..='\u{10ffff}'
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
    kind: u8,
    version: u32,
    by: Id,
    roster: &Place,
    content: &[u8],
) -> Vec<u8> {
    [
        &household.as_bytes()[..],
        &slot.to_bytes(),
        &[kind],
        &version.to_be_bytes(),
        by.as_bytes(),
        &roster.number.to_be_bytes(),
        &roster.fingerprint,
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
