//! The household as a device shows it, put together from the list of members and
//! the sealed records. The server never sees one: names, absences and settings are
//! not for it to read.

use std::iter;

use rand_core::CryptoRng;

use crate::device::Seen;
use crate::keys::{HouseholdKey, KeyRing, MemberSecret};
use crate::record::{Given, Part, Profile, Reading, Said, SealedRecord, Settings, Slot, Unread};
use crate::roster::Roster;
use crate::{Action, Id, Refusal, Role, may};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub id: Id,
    /// A former member has the role of a plain one.
    pub role: Role,
    /// Whether they have an account to sign in with.
    pub login: bool,
    pub away: bool,
    /// False once removed. They stay listed, for what they did.
    pub present: bool,
    /// Without one, people see "Former member", or no name.
    pub profile: Option<Profile>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Household {
    /// `None` as long as no record gives them.
    pub settings: Option<Settings>,
    /// Everyone who was ever here, in the order of the list.
    pub members: Vec<Member>,
    /// The records of which something was left out, or everything, or that nobody
    /// answers for, and why. Also those that should be there and are not.
    pub ignored: Vec<(Slot, Unread)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// All of them, in the place of the present ones.
    Settings(Settings),
    Away {
        of: Id,
        away: bool,
    },
    Profile {
        of: Id,
        profile: Profile,
    },
}

/// Why a change is not made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rejected {
    /// The member may not make it.
    Refused(Refusal),
    /// The text cannot be the name of a time zone.
    BadTimeZone,
    /// The text cannot be what people call a member or a household.
    BadName,
    /// The number is not that of a day of the week.
    BadFirstDay,
    /// The secret or the household key is not the present one of the list.
    WrongKeys,
    /// Something in the present record cannot be taken over, and the caller did not
    /// say that it may be lost. Or the record is not the one that this device saw, and
    /// no other device would take what follows it: see `Present`.
    Unread(Unread),
    /// No record can follow the present one: it is another one's, or has the last
    /// version there is.
    NoneAfter,
}

/// What stands where a record is written.
#[derive(Clone, Copy, Debug)]
pub enum Present<'a> {
    /// There is none. If the device ever saw one there, nothing is written: the server
    /// would take only version 1 again, and every device that saw that one or a later
    /// one refuses it. That ends when the server gives back what is missing. For this
    /// device alone, signing in again ends it too, as it then has seen nothing.
    None,
    /// Everything in it is kept, or nothing is written. A part that is worth
    /// nothing is no loss if the change takes its place.
    Keep(&'a SealedRecord),
    /// Whatever cannot be taken over is lost, for good. Only for someone who was
    /// told so and wants it.
    ///
    /// That holds for what this device has seen to be false too: nothing in it is taken
    /// over. But if the next version is not higher than the one that was seen, nothing
    /// is written even so. The server takes no other version, and the devices would
    /// refuse this one.
    Replace(&'a SealedRecord),
}

impl Household {
    /// Puts together what the list and the records say. What is not allowed, or
    /// does not open, is left out and hides nothing else. What is missing is told, and
    /// what does not fit the records that this device has `seen`. Those that are taken
    /// are added to them.
    pub fn open(
        roster: &Roster,
        keys: &KeyRing,
        records: &[SealedRecord],
        given: Given,
        seen: &mut Seen,
    ) -> Self {
        let mut household = Self {
            settings: None,
            members: members(roster),
            ignored: Vec::new(),
        };
        let mut there = Vec::new();
        for record in records {
            let slot = record.slot;
            let fault = if there.contains(&slot) {
                Some(Unread::Broken)
            } else {
                let before = seen.fault_of(record);
                before.or_else(|| household.take(record, roster, keys, given, seen))
            };
            there.push(slot);
            // One reason for each record.
            let listed = household
                .ignored
                .iter()
                .any(|(ignored, _)| *ignored == slot);
            if let Some(why) = fault
                && !listed
            {
                household.ignored.push((slot, why));
            }
        }
        let members = roster.people().into_iter();
        let members = members.map(|person| Slot::Member(person.id));
        for slot in iter::once(Slot::Household).chain(members) {
            if !there.contains(&slot) {
                household.ignored.push((slot, Unread::Missing));
            }
        }
        household
    }

    /// The record that makes this change, for the caller to send. What it does not
    /// touch in the present record stays as it is, signed by who wrote it. The list,
    /// the keys and the present record are those that the device has just fetched,
    /// together, and `seen` is what it keeps since then.
    #[expect(
        clippy::too_many_arguments,
        reason = "each is of another type, so that none is taken for another"
    )]
    pub fn write(
        roster: &Roster,
        keys: &KeyRing,
        present: Present<'_>,
        by: Id,
        secret: &MemberSecret,
        seen: &Seen,
        change: Change,
        rng: &mut impl CryptoRng,
    ) -> Result<SealedRecord, Rejected> {
        may(by, &action(&change), &roster.people()).map_err(Rejected::Refused)?;
        let public = roster
            .public_of(by)
            .ok_or(Rejected::Refused(Refusal::NoLogin))?;
        if *public != secret.public() {
            return Err(Rejected::WrongKeys);
        }
        let key = present_key(roster, keys)?;
        let (slot, said) = change.into_part();
        said.check()?;
        let version = next_version(slot, present).ok_or(Rejected::NoneAfter)?;
        if version <= seen.version_of(slot) {
            return Err(Rejected::Unread(match present {
                Present::None => Unread::Missing,
                Present::Keep(_) | Present::Replace(_) => Unread::Older,
            }));
        }

        let before = match present {
            Present::None => Reading::default(),
            Present::Replace(record) if seen.fault_of(record).is_some() => Reading::default(),
            Present::Replace(record) => record.read(roster, keys, Given::Together),
            Present::Keep(record) => {
                if let Some(why) = seen.fault_of(record) {
                    return Err(Rejected::Unread(why));
                }
                let before = record.read(roster, keys, Given::Together);
                if let Some(why) = before.loss(said.kind()) {
                    return Err(Rejected::Unread(why));
                }
                before
            }
        };
        let mut parts: Vec<Part> = before.parts.into_iter().map(|(part, _)| part).collect();
        parts.retain(|part| part.kind != said.kind() as u8);
        parts.push(Part::sign(&said, slot, version, by, secret, roster));
        parts.sort_unstable_by_key(|part| part.kind);
        let household = roster.household();
        Ok(SealedRecord::seal(
            household, slot, version, key, &parts, rng,
        ))
    }

    /// Takes over what the record says, and tells what is wrong with it. About
    /// someone who is not in the list nothing is right.
    fn take(
        &mut self,
        record: &SealedRecord,
        roster: &Roster,
        keys: &KeyRing,
        given: Given,
        seen: &mut Seen,
    ) -> Option<Unread> {
        let reading = record.read(roster, keys, given);
        if reading.is_answered_for() {
            seen.note(record);
        }
        let fault = reading.fault();
        for (_, said) in reading.parts {
            match (record.slot, said) {
                (Slot::Household, Said::Settings(settings)) => {
                    self.settings = Some(settings);
                }
                (Slot::Member(id), said) => self.update(id, said),
                (Slot::Household, _) => {}
            }
        }
        fault
    }

    fn update(&mut self, of: Id, said: Said) {
        let Some(member) = self.members.iter_mut().find(|member| member.id == of) else {
            return;
        };
        match said {
            Said::Profile(profile) => member.profile = Some(profile),
            // Who is no longer here is not away either.
            Said::Away(away) => member.away = away && member.present,
            Said::Settings(_) => {}
        }
    }
}

impl Change {
    /// The record that it is about, and what it says there.
    fn into_part(self) -> (Slot, Said) {
        match self {
            Self::Settings(settings) => (Slot::Household, Said::Settings(settings)),
            Self::Away { of, away } => (Slot::Member(of), Said::Away(away)),
            Self::Profile { of, profile } => (Slot::Member(of), Said::Profile(profile)),
        }
    }
}

/// The present household key, with which alone something new is sealed or locked. The
/// keys must have been opened for this list.
pub(crate) fn present_key<'a>(
    roster: &Roster,
    keys: &'a KeyRing,
) -> Result<&'a HouseholdKey, Rejected> {
    let present = keys.present();
    present
        .filter(|_| keys.present_notice() == roster.key())
        .ok_or(Rejected::WrongKeys)
}

/// Everyone in the list, before anything is known about them from records.
fn members(roster: &Roster) -> Vec<Member> {
    let people = roster.people();
    let everyone = roster.everyone().into_iter();
    everyone
        .map(|id| {
            let person = people.iter().find(|person| person.id == id);
            Member {
                id,
                role: person.map_or(Role::Member, |person| person.role),
                login: person.is_some_and(|person| person.login),
                away: false,
                present: person.is_some(),
                profile: None,
            }
        })
        .collect()
}

/// What has to be allowed for a change to be made.
fn action(change: &Change) -> Action {
    match *change {
        Change::Settings(_) => Action::ChangeSettings,
        Change::Away { of, .. } => Action::SetAway { of },
        Change::Profile { of, .. } => Action::ChangeProfile { of },
    }
}

/// The version of the record that follows `present`.
fn next_version(slot: Slot, present: Present<'_>) -> Option<u32> {
    match present {
        Present::None => Some(1),
        Present::Keep(record) | Present::Replace(record) if record.slot == slot => {
            record.version.checked_add(1)
        }
        Present::Keep(_) | Present::Replace(_) => None,
    }
}

#[cfg(test)]
mod tests;
