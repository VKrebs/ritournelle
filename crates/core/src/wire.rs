//! What devices and the server send each other.
//!
//! The server cannot read what a household writes, and a device believes nothing
//! that the server says. So each checks what it receives with the code below: the
//! server with `Submitted::check`, a device with `Everything::open`.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::Id;
use crate::household::Household;
use crate::keys::{self, HouseholdKey, KeyNotice, KeyRing, MemberSecret, Older, Public};
use crate::record::{SealedRecord, Slot};
use crate::roster::{Refused, Roster, RosterChange, SignedEntry};
use crate::unlock::Anchor;

/// The number that every message begins with. A message that changes takes the
/// next one, so that an older server or device says that it is too old, and not
/// that the message is damaged.
const FORMAT: u8 = 1;

/// All that a member's device needs, as the server has it. Nothing in it is to be
/// believed before `open` has checked it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Everything {
    /// The list of members, from the founding on.
    pub entries: Vec<SignedEntry>,
    /// The household keys that are locked for this member, with their numbers.
    pub locks: Vec<(u32, Vec<u8>)>,
    pub older: Vec<Older>,
    pub records: Vec<SealedRecord>,
    /// The invitations that the server still has, and when each expires, in
    /// seconds since 1970. The list of members has no time, so an expired one
    /// stays open there. Only the server says this, and nobody signs it: if it
    /// lies, a link lives longer, or gets no new key.
    pub invitations: Vec<(Id, i64)>,
}

/// A signed change of the list of members, with all that has to come with it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Submitted {
    pub entry: SignedEntry,
    /// An earlier household key, sealed with the new one.
    pub older: Option<Older>,
    /// The household key, locked for each of these members and invitations.
    pub locks: Vec<(Id, Vec<u8>)>,
    /// What the household calls a member who is added.
    pub record: Option<SealedRecord>,
    /// Whether the record of a removed member goes too.
    pub forget: bool,
}

/// Something that is sent as a whole. The order and the types of its fields are
/// its form.
pub trait Message: Serialize + DeserializeOwned {
    fn to_bytes(&self) -> Vec<u8> {
        postcard::to_extend(self, vec![FORMAT]).expect("plain values always have a form")
    }

    /// Reads the form, and checks nothing else.
    fn from_bytes(bytes: &[u8]) -> Result<Self, Refused> {
        let rest = match bytes {
            [FORMAT, rest @ ..] => rest,
            [newer, ..] if *newer > FORMAT => return Err(Refused::TooNew),
            _ => return Err(Refused::Broken),
        };
        let message: Self = postcard::from_bytes(rest).map_err(|_| Refused::Broken)?;
        // Refuses bytes left over, and a number written longer than needed.
        if message.to_bytes() != bytes {
            return Err(Refused::Broken);
        }
        Ok(message)
    }
}

impl Message for Everything {}
impl Message for Submitted {}
impl Message for SealedRecord {}

/// What a device knows once it has checked everything.
#[derive(Debug)]
pub struct Opened {
    /// The device keeps it, and gives it as `known` the next time.
    pub roster: Roster,
    /// Up to the newest key that can be reached. That is an earlier one than the
    /// list announces if someone kept the present one from this member. Then the
    /// device can still read what came before, and make a new key with a removal,
    /// but writes no record.
    pub keys: KeyRing,
    pub household: Household,
}

/// Why a device takes nothing of what the server gave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotOpened {
    /// The list of members is not right, or too new for this device.
    List(Refused),
    /// The list does not go on from the one that the device knows: the server
    /// holds back changes, or shows others.
    OtherList,
    /// By a list that is right, this is not a present member with a login.
    NotAMember,
    /// The member has other keys by now.
    OtherKeys,
    /// None of the locks gives a household key that the list announces.
    NoKey,
}

impl Everything {
    /// Checks everything and puts it together, for the device of `member`.
    /// `anchor` is what the device knows its household by, and `known` the list
    /// that it had before, if it had one.
    pub fn open(
        &self,
        member: Id,
        secret: &MemberSecret,
        anchor: &Anchor,
        known: Option<&Roster>,
    ) -> Result<Opened, NotOpened> {
        let roster = Roster::read(&self.entries, anchor).map_err(NotOpened::List)?;
        if known.is_some_and(|known| !roster.continues(known)) {
            return Err(NotOpened::OtherList);
        }
        let public = roster.public_of(member).ok_or(NotOpened::NotAMember)?;
        if *public != secret.public() {
            return Err(NotOpened::OtherKeys);
        }
        let keys = self
            .open_keys(&roster, member, secret)
            .ok_or(NotOpened::NoKey)?;
        let household = Household::open(&roster, &keys, &self.records);
        Ok(Opened {
            roster,
            keys,
            household,
        })
    }

    /// The household keys up to the newest that a lock gives. A useless lock must
    /// not keep a manager from removing whoever made it.
    fn open_keys(&self, roster: &Roster, member: Id, secret: &MemberSecret) -> Option<KeyRing> {
        let household = roster.household();
        let unlock = |notice: &KeyNotice| {
            let mut locks = self.locks.iter().filter(|(of, _)| *of == notice.number);
            locks.find_map(|(_, locked)| {
                let with = secret.receiving();
                HouseholdKey::unlock(household, member, with, locked, notice).ok()
            })
        };
        let notices = roster.notices();
        let (upto, newest) = (1..=notices.len())
            .rev()
            .find_map(|upto| Some((upto, unlock(&notices[upto - 1])?)))?;
        KeyRing::open(household, newest, &self.older, &notices[..upto]).ok()
    }
}

/// Who a new household key is locked for, once `roster` holds the change that
/// brings it: each present member with a login, and each open invitation that the
/// server still has, which are `kept`.
pub fn holders<'a>(roster: &'a Roster, kept: &[(Id, i64)]) -> Vec<(Id, &'a Public)> {
    let people = roster.people().into_iter();
    let members = people.filter_map(|person| Some((person.id, roster.public_of(person.id)?)));
    let open = roster.invitations().into_iter();
    let links = open
        .filter(|invitation| kept.iter().any(|(id, _)| *id == invitation.id))
        .map(|invitation| (invitation.id, &invitation.public));
    members.chain(links).collect()
}

impl Submitted {
    /// Whether the change comes with all that it needs, and nothing else. `roster`
    /// is the list with the change, and `kept` the invitations that the server
    /// still has after it.
    ///
    /// The server cannot tell what is inside the locks, the older key and the
    /// record: whoever opens them finds out.
    pub fn check(&self, roster: &Roster, kept: &[(Id, i64)]) -> Result<(), Refused> {
        let mut added = None;
        let mut locked_for = Vec::new();
        let mut brings_a_key = false;
        let mut may_forget = false;
        match self.entry.read()?.change {
            // They have addresses of their own, for someone who is no member yet.
            RosterChange::Found { .. } | RosterChange::Join { .. } => {
                return Err(Refused::Broken);
            }
            RosterChange::CancelInvitation { .. } | RosterChange::ChangeRole { .. } => {}
            RosterChange::Add { member } => added = Some(member),
            RosterChange::Invite { invitation, .. } => locked_for.push(invitation),
            RosterChange::Remove { .. } => (brings_a_key, may_forget) = (true, true),
            RosterChange::RenewKeys { .. } => brings_a_key = true,
        }
        if brings_a_key {
            let holders = holders(roster, kept).into_iter();
            locked_for.extend(holders.map(|(holder, _)| holder));
        }

        if self.forget && !may_forget {
            return Err(Refused::Broken);
        }
        self.check_record(added, roster)?;
        self.check_older(brings_a_key.then_some(roster.key().number))?;
        self.check_locks(&locked_for, brings_a_key, roster)
    }

    /// The first record of `added`, or none.
    fn check_record(&self, added: Option<Id>, roster: &Roster) -> Result<(), Refused> {
        match (&self.record, added) {
            (None, None) => Ok(()),
            (Some(record), Some(member)) if record.slot == Slot::Member(member) => {
                record.check_follows(None, roster)
            }
            _ => Err(Refused::Broken),
        }
    }

    /// One earlier key, sealed with the new one, `next`, or none. Which one is for
    /// the author to say: they may lack the one just before.
    fn check_older(&self, next: Option<u32>) -> Result<(), Refused> {
        let sound = match (&self.older, next) {
            (None, None) => true,
            (Some(older), Some(next)) => {
                older.sealed_with == next
                    && (1..next).contains(&older.number)
                    && older.has_a_right_size()
            }
            _ => false,
        };
        if sound { Ok(()) } else { Err(Refused::Broken) }
    }

    /// One lock for each of `holders`, and no other.
    fn check_locks(
        &self,
        holders: &[Id],
        brings_a_key: bool,
        roster: &Roster,
    ) -> Result<(), Refused> {
        let given = |holder: Id| self.locks.iter().filter(move |(id, _)| *id == holder);
        let sound = self.locks.iter().all(|(holder, locked)| {
            let once = given(*holder).count() == 1;
            once && locked.len() == keys::LOCK
        });
        if !sound || holders.iter().any(|holder| given(*holder).count() == 0) {
            return Err(Refused::Broken);
        }
        let mut too_many = self.locks.iter().map(|(holder, _)| *holder);
        too_many.try_for_each(|holder| {
            if holders.contains(&holder) {
                return Ok(());
            }
            // It expired since the device looked: honest, and right the next time.
            let expired = brings_a_key && roster.invitations().iter().any(|one| one.id == holder);
            Err(if expired {
                Refused::OutOfDate
            } else {
                Refused::Broken
            })
        })
    }
}

#[cfg(test)]
mod tests;
