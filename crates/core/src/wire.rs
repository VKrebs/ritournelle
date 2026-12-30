//! What devices and the server send each other.
//!
//! The server cannot read what a household writes, and a device believes nothing
//! that the server says. So each checks what it receives with the code below: the
//! server with `Submitted::check` and `SetUp::check`, a device with `Kept::open`.

use std::collections::BTreeSet;
use std::fmt;

use rand_core::CryptoRng;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::crypto::Receiving;
use crate::device::{DeviceName, Seen};
use crate::form;
use crate::household::Household;
use crate::keys::{self, HouseholdKey, KeyRing, MemberSecret, Older, Public};
use crate::record::{Given, SealedRecord, Slot};
use crate::roster::{Refused, Roster, RosterChange, SignedEntry};
use crate::unlock::{Anchor, Place, Proof, UserName, Work, looks_like_a_lock};
use crate::{Id, Refusal};

/// The number that every message begins with. A message that changes takes the
/// next one, so that an older server or device says that it is too old, and not
/// that the message is damaged.
const FORMAT: u8 = 1;

/// How long an invitation can be used, in seconds.
pub const INVITATION_TIME: i64 = 7 * 24 * 3600;

/// The most members with a login and open invitations that a household has together.
/// Each gets a lock of every new household key, and all of them have to fit into one
/// change: with more, nobody could be removed any more.
const MOST_HOLDERS: usize = 200;

/// How far the clocks of a device and of the server may be apart, in seconds,
/// before the server refuses what the device made of the time.
const CLOCKS_DIFFER: i64 = 3600;

/// The most characters of a setup code as it is typed, with room for any spaces.
const LONGEST_CODE: usize = 64;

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
}

/// A signed change of the list of members, with all that has to come with it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Submitted {
    pub entry: SignedEntry,
    /// Earlier household keys, sealed with the new one: as many as it takes to lead
    /// to all that the author has.
    pub older: Vec<Older>,
    /// The household key, locked for each of these members and invitations.
    pub locks: Vec<(Id, Vec<u8>)>,
    /// What the household calls a member who is added.
    pub record: Option<SealedRecord>,
    /// Whether the record of a removed member goes too.
    pub forget: bool,
}

/// Older household keys sealed with the present one, which leads to them no more, as
/// someone sealed something false in their place. Any member with a login sends them,
/// without a change of the list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mended {
    pub older: Vec<Older>,
}

/// Asks how much work the password of this user takes. The answer is a `Work`, also for
/// a name that nobody has.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskWork {
    pub user_name: UserName,
}

/// Signs in with a password, which is not in it.
#[derive(Serialize, Deserialize)]
pub struct SignIn {
    pub user_name: UserName,
    pub proof: Proof,
    pub device: DeviceName,
}

/// What a device gets that signed in: the member's keys, locked with their password,
/// and whose they are, which `unlock` asks for. A server that says something false
/// there gives a lock that does not open.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedIn {
    pub household: Id,
    pub member: Id,
    pub lock: Vec<u8>,
}

/// The member's keys, locked again with the same password, so that a new device gets a
/// later place in the list of members with them. Whoever is signed in sends it for
/// their own password.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasswordLock {
    pub lock: Vec<u8>,
}

/// Asks whether this is the setup code, before anyone fills in the rest.
#[derive(Serialize, Deserialize)]
pub struct CheckCode {
    /// As it was typed.
    pub code: String,
}

/// Everything that begins a household, with the account of its first manager. It is
/// stored as a whole, or not at all. `device::set_up` makes it.
#[derive(Serialize, Deserialize)]
pub struct SetUp {
    /// The setup code, as it was typed.
    pub code: String,
    pub user_name: UserName,
    /// The device chose it. Whoever signs in with this name later is told the same.
    pub work: Work,
    pub proof: Proof,
    /// The manager's keys, locked twice.
    pub password_lock: Vec<u8>,
    pub recovery_lock: Vec<u8>,
    pub founding: Submitted,
    pub settings: SealedRecord,
    /// The name of the manager.
    pub profile: SealedRecord,
    pub device: DeviceName,
}

// They hold the proof of a password, the setup code, or both. So nothing of them can
// come into a log, not even by mistake.
impl fmt::Debug for SignIn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SignIn")
    }
}

impl fmt::Debug for CheckCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CheckCode")
    }
}

impl fmt::Debug for SetUp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SetUp")
    }
}

/// Something that is sent as a whole. The order and the types of its fields are
/// its form.
pub trait Message: Serialize + DeserializeOwned {
    /// Plain bytes, which nobody wipes. Those of `SignIn` and `SetUp` hold the proof of
    /// a password: only to send them, and never to log or keep.
    fn to_bytes(&self) -> Vec<u8> {
        form::write(FORMAT, self)
    }

    /// Reads the form, and checks nothing else. The form of a user name or of the name
    /// of a device is part of it.
    fn from_bytes(bytes: &[u8]) -> Result<Self, Refused> {
        Ok(form::read(FORMAT, bytes)?)
    }
}

impl Message for Everything {}
impl Message for Submitted {}
impl Message for Mended {}
impl Message for SealedRecord {}
impl Message for AskWork {}
impl Message for Work {}
impl Message for SignIn {}
impl Message for SignedIn {}
impl Message for SetUp {}
impl Message for PasswordLock {}
impl Message for CheckCode {}

/// What a device knows once it has checked everything.
#[derive(Debug)]
pub struct Opened {
    /// The device keeps it, and gives it as `known` the next time.
    pub roster: Roster,
    /// Every key that can be reached.
    pub keys: KeyRing,
    /// Whether the present key of the list is not among them. Someone kept it from
    /// this member with a lock that gives nothing, or the server holds it back; the
    /// device cannot tell which. It still reads what came before, but writes no
    /// record and invites nobody. A change that brings a new key ends this.
    pub lacks_present_key: bool,
    pub household: Household,
}

impl Opened {
    /// What to send so that whoever has the present key alone reads all that this
    /// device can read. `None` if they do already, or if the present key is missing
    /// here.
    pub fn mend(&self, rng: &mut impl CryptoRng) -> Option<Mended> {
        let older = self.keys.mend(self.roster.household(), rng);
        (!older.is_empty()).then_some(Mended { older })
    }
}

impl Mended {
    /// Whether the server can take it, for the present list. It cannot tell whether the
    /// keys are right: it keeps those of each member, and a device takes the first that
    /// is.
    pub fn check(&self, roster: &Roster) -> Result<(), Refused> {
        let present = roster.key().number;
        if self.older.is_empty() {
            return Err(Refused::Broken);
        }
        if self.older.iter().all(|older| older.sealed_with < present) {
            return Err(Refused::OutOfDate);
        }
        check_sealed_with(&self.older, present)
    }
}

/// Why a device takes nothing of what the server gave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotOpened {
    /// The list of members is not right, or too new for this device.
    List(Refused),
    /// The list does not go on from the one that the device knows, or lacks the entry
    /// that it got with its keys: the server holds back changes, or shows others.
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
    /// `anchor` and `since` are what the device got with its keys: how it knows its
    /// household, and an entry that the list must have. `known` is the list that it
    /// had before, if it had one.
    ///
    /// A device that keeps something uses `Kept::open`, which also knows the records
    /// that it saw.
    pub fn open(
        &self,
        member: Id,
        secret: &MemberSecret,
        anchor: &Anchor,
        since: &Place,
        known: Option<&Roster>,
    ) -> Result<Opened, NotOpened> {
        self.open_after(member, secret, anchor, since, known, &mut Seen::default())
    }

    /// The same for a device that has `seen` records before. Those that it takes now are
    /// added.
    pub(crate) fn open_after(
        &self,
        member: Id,
        secret: &MemberSecret,
        anchor: &Anchor,
        since: &Place,
        known: Option<&Roster>,
        seen: &mut Seen,
    ) -> Result<Opened, NotOpened> {
        let roster = Roster::read(&self.entries, anchor, since);
        let roster = roster.map_err(|refused| match refused {
            Refused::OtherList => NotOpened::OtherList,
            other => NotOpened::List(other),
        })?;
        if known.is_some_and(|known| !roster.continues(known)) {
            return Err(NotOpened::OtherList);
        }
        let public = roster.public_of(member).ok_or(NotOpened::NotAMember)?;
        if *public != secret.public() {
            return Err(NotOpened::OtherKeys);
        }
        let keys = self
            .open_keys(&roster, member, secret.receiving())
            .ok_or(NotOpened::NoKey)?;
        let household = Household::open(&roster, &keys, &self.records, Given::Together, seen);
        Ok(Opened {
            roster,
            lacks_present_key: keys.present().is_none(),
            keys,
            household,
        })
    }

    /// The household keys that the locks give, all of them, and those that these
    /// lead to. A member who makes a useless lock, or seals a false older key, takes
    /// nothing away from whoever was here before.
    fn open_keys(&self, roster: &Roster, holder: Id, with: &Receiving) -> Option<KeyRing> {
        let household = roster.household();
        let notices = roster.notices();
        let unlock = |(number, locked): &(u32, Vec<u8>)| {
            let notice = notices.iter().find(|notice| notice.number == *number)?;
            HouseholdKey::unlock(household, holder, with, locked, notice).ok()
        };
        let own = self.locks.iter().filter_map(unlock).collect();
        KeyRing::open(household, own, &self.older, notices).ok()
    }
}

/// Who a new household key is locked for, once `roster` holds the change that
/// brings it: each present member with a login, and each open invitation that has
/// not expired at `now`.
pub fn holders(roster: &Roster, now: i64) -> Vec<(Id, &Public)> {
    let links = roster.invitations().into_iter();
    let links = links.filter(|invitation| invitation.expires_at > now);
    let links = links.map(|invitation| (invitation.id, &invitation.public));
    members_with_keys(roster).chain(links).collect()
}

/// The present members with a login.
fn members_with_keys(roster: &Roster) -> impl Iterator<Item = (Id, &Public)> {
    let people = roster.people().into_iter();
    people.filter_map(|person| Some((person.id, roster.public_of(person.id)?)))
}

impl Submitted {
    /// Whether the change comes with all that it needs, and nothing else, for the
    /// server. `roster` is the list with the change, and `now` the time by the
    /// server's clock, in seconds since 1970. That of the device may differ a little:
    /// see `check_locks`.
    ///
    /// The server cannot tell what is inside the locks, the older keys and the
    /// record: whoever opens them finds out.
    pub fn check(&self, roster: &Roster, now: i64) -> Result<(), Refused> {
        let change = self.entry.read()?.change;
        match change {
            RosterChange::Invite { expires_at, .. } => {
                check_expiry(expires_at, now)?;
                check_room(roster, now)?;
            }
            RosterChange::Join { invitation, .. } => {
                // As one that was used or cancelled, which the list refuses.
                let link = roster.any_invitation(invitation);
                if link.is_none_or(|link| link.expires_at <= now) {
                    return Err(Refused::NotAllowed(Refusal::NotAMember));
                }
            }
            _ => {}
        }
        if self.forget && !matches!(change, RosterChange::Remove { .. }) {
            return Err(Refused::Broken);
        }
        let added = match change {
            RosterChange::Add { member } => Some(member),
            _ => None,
        };
        self.check_record(added, roster)?;
        self.check_older(change.brings_a_key().then_some(roster.key().number))?;
        self.check_locks(&change, roster, now)
    }

    /// The first record of `added`, or none.
    fn check_record(&self, added: Option<Id>, roster: &Roster) -> Result<(), Refused> {
        match (&self.record, added) {
            (None, None) => Ok(()),
            (Some(record), Some(member)) => check_first(record, Slot::Member(member), roster),
            _ => Err(Refused::Broken),
        }
    }

    /// Earlier keys, each once and sealed with the new one, `next`, or none if there
    /// is no new one, or nothing before it. Which ones is for the author to say: only
    /// they know what they have, and what is false among the older keys that are
    /// there.
    fn check_older(&self, next: Option<u32>) -> Result<(), Refused> {
        let next = next.unwrap_or(1);
        if self.older.is_empty() != (next == 1) {
            return Err(Refused::Broken);
        }
        check_sealed_with(&self.older, next)
    }

    /// One lock for each holder of a new key, or for a new invitation, and no other.
    ///
    /// Whether an invitation has expired, the device tells by its own clock. So a
    /// lock for one that is open in the list is taken in any case, and one that is
    /// missing is no fault if the invitation has an hour left or less. The server
    /// keeps no lock for one that has expired by its own clock.
    ///
    /// One that is missing for longer is the fault of a clock, and to look again would
    /// not help: the entry follows the list in which the invitation is open, so its
    /// author knew it. Who did not is told so before, as their entry follows an
    /// earlier list.
    fn check_locks(&self, change: &RosterChange, roster: &Roster, now: i64) -> Result<(), Refused> {
        let mut given = BTreeSet::new();
        for (holder, locked) in &self.locks {
            if locked.len() != keys::LOCK || !given.insert(*holder.as_bytes()) {
                return Err(Refused::Broken);
            }
        }
        let has = |holder: Id| given.contains(holder.as_bytes());
        let (needed, links) = if change.brings_a_key() {
            let members = members_with_keys(roster).map(|(member, _)| member);
            (members.collect(), roster.invitations())
        } else if let RosterChange::Invite { invitation, .. } = *change {
            (vec![invitation], Vec::new())
        } else {
            (Vec::new(), Vec::new())
        };
        let for_links = links.iter().filter(|link| has(link.id)).count();
        let sound = needed.iter().all(|holder| has(*holder));
        if !sound || given.len() != needed.len() + for_links {
            return Err(Refused::Broken);
        }
        let mut left_out = links.iter().filter(|link| !has(link.id));
        if left_out.any(|link| link.expires_at > now + CLOCKS_DIFFER) {
            return Err(Refused::WrongTime);
        }
        Ok(())
    }
}

impl PasswordLock {
    /// Whether the server can take it. What it holds, and whether the password still
    /// opens it, only the device can tell.
    pub fn check(&self) -> Result<(), Refused> {
        if looks_like_a_lock(&self.lock) {
            Ok(())
        } else {
            Err(Refused::Broken)
        }
    }
}

impl SetUp {
    /// Whether this makes a whole household, as far as the server can see, and the list
    /// of its members then. The server asks before it stores anything. It checks by
    /// itself the setup code, that there is no household yet, and that the user name is
    /// in its form (NFKC); the rest of that form was checked when this was read.
    ///
    /// What is sealed only the devices can check: the settings, the name of the manager,
    /// and whether the locks open. Nor can it tell whose founding this is: whoever has the
    /// setup code can send one that someone else signed, which is then of no use to them.
    pub fn check(&self, now: i64) -> Result<Roster, Refused> {
        let founding = &self.founding.entry;
        let roster = Roster::begun_with(founding)?;
        self.founding.check(&roster, now)?;
        let manager = founding.read()?.by;
        check_first(&self.settings, Slot::Household, &roster)?;
        check_first(&self.profile, Slot::Member(manager), &roster)?;
        let sound = looks_like_a_lock(&self.password_lock)
            && looks_like_a_lock(&self.recovery_lock)
            && self.work.is_for_a_new_lock()
            && self.code.chars().count() <= LONGEST_CODE;
        if sound {
            Ok(roster)
        } else {
            Err(Refused::Broken)
        }
    }
}

/// Whether this can be the first record in that place.
fn check_first(record: &SealedRecord, slot: Slot, roster: &Roster) -> Result<(), Refused> {
    if record.slot != slot {
        return Err(Refused::Broken);
    }
    record.check_follows(None, roster)
}

/// Whether these are keys before number `with`, sealed with it, each once and not too
/// many.
fn check_sealed_with(older: &[Older], with: u32) -> Result<(), Refused> {
    let mut seen = BTreeSet::new();
    let sound = older.iter().all(|older| {
        older.sealed_with == with
            && (1..with).contains(&older.number)
            && older.has_a_right_size()
            && seen.insert(older.number)
    });
    if sound && older.len() <= keys::MOST_OLDER {
        Ok(())
    } else {
        Err(Refused::Broken)
    }
}

/// Whether there are not too many who get each new key, with a new invitation.
pub(crate) fn check_room(roster: &Roster, now: i64) -> Result<(), Refused> {
    if holders(roster, now).len() > MOST_HOLDERS {
        return Err(Refused::Full);
    }
    Ok(())
}

/// Whether an invitation ends when it should. If not, the clock of the device is
/// wrong, or the app was changed so that a link works for ever.
fn check_expiry(expires_at: i64, now: i64) -> Result<(), Refused> {
    let latest = now + INVITATION_TIME + CLOCKS_DIFFER;
    if expires_at <= now || expires_at > latest {
        return Err(Refused::WrongTime);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
