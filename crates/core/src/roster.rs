//! The signed list of members: who belongs to a household, and who may do what.
//!
//! It is a list of changes from the founding on. Each is signed by its author
//! and names the one before it by fingerprint, so that nothing in it can be
//! changed, left out or put elsewhere. The server and every device check it with
//! the code below, and believe nothing else about the members. It is not sealed:
//! it holds only what the server may know.
//!
//! What it cannot show is that a dishonest server holds back its end, or keeps
//! two devices on two different ends: gives each only the changes of some
//! members. A device keeps the list that it knows, and takes no other that does
//! not go on from there: `continues` tells. So it is never led back, nor from one
//! end to the other. A new device takes no list that lacks what the known one knew.
//! And whatever a member writes names the last entry that they knew, by number and
//! fingerprint, a `Place`: two devices on two ends notice it as soon as one reads
//! what the other wrote.
//!
//! Checking a list costs one or two signature checks for each change. A new
//! identifier or key is compared with all earlier ones, which is quadratic in
//! the length of the list: nothing for a household.

use serde::{Deserialize, Serialize};

use crate::crypto::{self, Signature};
use crate::keys::{HouseholdKey, KeyNotice, LinkSecret, MemberSecret, Public};
use crate::unlock::{Anchor, Place};
use crate::{Action, Id, Person, Refusal, Role, may};

const SIGN_PURPOSE: &str = "ritournelle/v1/roster-entry";
const SECOND_PURPOSE: &str = "ritournelle/v1/roster-entry-second";
const FINGERPRINT_PURPOSE: &str = "ritournelle/v1/roster-entry-name";

/// The number that the bytes of an entry begin with. A new kind of change takes
/// the next one, and so does a new role, so that an older device says that it is too
/// old for the list and not that the list is damaged.
///
/// It stands for more than the form: every rule that decides whether an entry is
/// taken is part of it, here and in `permission`. Everyone reads the whole list again
/// each time. A rule that refused later what it allowed before would make a list
/// unreadable for good, and one that differs between two versions would split a
/// household.
///
/// `TooNew` is told before any signature is checked, so a dishonest server can claim
/// it. It gains nothing but to stop a device, which it can do anyway. An app must not
/// answer it by getting itself from another place than usual.
const FORMAT: u8 = 1;

/// What the first entry says of the one before it.
const NONE_BEFORE: [u8; 32] = [0; 32];

/// One change of the list. Its bytes are signed and kept for good, so the order
/// and the types of the fields never change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub household: Id,
    /// From 1 on, without a gap.
    pub number: u32,
    /// The fingerprint of the entry before, zeros in the first one.
    pub previous: [u8; 32],
    pub by: Id,
    pub change: RosterChange,
    /// The household key from now on, if the change brings a new one.
    pub key: Option<KeyNotice>,
}

/// The order of the kinds and of their fields is part of the form: never change
/// it, and give a new kind a new format number.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RosterChange {
    /// The first change, by the first manager.
    Found {
        member: Id,
        public: Public,
    },
    /// A member by name only, without a login.
    Add {
        member: Id,
    },
    /// A link for a new person, or for a member without a login. `public` is
    /// made from the secret in the link, and `expires_at` is in seconds since 1970.
    /// The list has no other time, and no rule here compares it with a clock: see
    /// `wire`.
    Invite {
        invitation: Id,
        to: Option<Id>,
        public: Public,
        expires_at: i64,
    },
    CancelInvitation {
        invitation: Id,
    },
    /// Someone with the link comes in, or gets their login. By themself.
    Join {
        invitation: Id,
        member: Id,
        public: Public,
    },
    ChangeRole {
        of: Id,
        to: Role,
    },
    Remove {
        of: Id,
    },
    /// Other keys for the author, such as after losing a device.
    RenewKeys {
        public: Public,
    },
}

/// Whose changes are counted together, for a limit on how fast the list grows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counted {
    /// Each member by themself: whoever lost a device must be able to shut it out,
    /// whatever others did.
    ForTheAuthor,
    ForTheHousehold,
}

/// An entry as it is sent and stored: the very bytes that were signed. The
/// order of the fields is part of the messages in `wire`: never change it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedEntry {
    pub entry: Vec<u8>,
    /// By the author. Who founds, or joins, signs with the keys they announce.
    pub signature: Signature,
    /// With the key of the link for `Join` and the new key for `RenewKeys`, to
    /// show that the author has it. Nothing else has one.
    pub second: Option<Signature>,
}

/// Why an entry or a list is not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The author may not do this. If they are not a member, or have no login,
    /// that is told without knowing who really wrote the entry: there is no key
    /// to check it with. Every other `NotAllowed` is told only to the true author.
    NotAllowed(Refusal),
    /// It does not follow the present end of the list: another change came
    /// first.
    OutOfDate,
    /// It was made by a newer version of these rules.
    TooNew,
    /// An invitation that would end in the past or too late, or a new household key that
    /// leaves out one which has not expired: the clock of the device is wrong. Only the
    /// server says so, as the list does not know the time.
    WrongTime,
    /// The household has as many members with a login and open invitations as it can.
    /// Only whoever knows the time can tell.
    Full,
    /// The whole list lacks an entry that is known to be in it: this is an older list,
    /// or another one.
    OtherList,
    /// It is damaged, false, or makes no sense.
    Broken,
}

/// An invitation that is still open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invitation {
    pub id: Id,
    pub by: Id,
    /// The member who gets a login with it, or a new person.
    pub to: Option<Id>,
    /// To lock the household key to.
    pub public: Public,
    /// In seconds since 1970. It stays open in the list after that.
    pub expires_at: i64,
}

/// A list of members that was checked from its first entry on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Roster {
    household: Id,
    /// Of the last entry.
    number: u32,
    /// Of each entry, in order.
    fingerprints: Vec<[u8; 32]>,
    /// Every household key announced, in order.
    notices: Vec<KeyNotice>,
    /// The entry that announced each of them.
    announced: Vec<u32>,
    /// Everyone who was ever here.
    members: Vec<Listed>,
    /// Every invitation ever, as no identifier or key is used twice.
    invited: Vec<Invited>,
}

/// A member, and since which entry each thing about them holds.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Listed {
    id: Id,
    /// The first is from when they came.
    roles: Vec<(u32, Role)>,
    /// None as long as they have no login.
    keys: Vec<(u32, Public)>,
    removed: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Invited {
    invitation: Invitation,
    open: bool,
}

/// The members as they were right after one entry, to judge what was written
/// then.
#[derive(Clone, Copy, Debug)]
pub struct View<'a> {
    roster: &'a Roster,
    number: u32,
}

/// How the signatures of an entry are checked, by the keys of its author and of
/// the second signature. It is `SignedEntry::check_signed`, except where the
/// server reads what it checked before.
type CheckSigned = fn(&SignedEntry, &Public, Option<&Public>) -> Result<(), Refused>;

impl RosterChange {
    /// Whether it brings a new household key: always when someone, or a link, must
    /// not open what comes next, and never otherwise. A link that was cancelled or
    /// used, or whose maker lost the role, still opens the present key for whoever
    /// kept a copy of what the server had.
    pub(crate) fn brings_a_key(&self) -> bool {
        match self {
            Self::Found { .. }
            | Self::CancelInvitation { .. }
            | Self::Join { .. }
            | Self::ChangeRole {
                to: Role::Member, ..
            }
            | Self::Remove { .. }
            | Self::RenewKeys { .. } => true,
            Self::Add { .. }
            | Self::Invite { .. }
            | Self::ChangeRole {
                to: Role::Manager, ..
            } => false,
        }
    }

    /// Whose limit counts it, if it makes the list longer without closing anything.
    /// Nothing ever shortens the list, so the server limits how many of these it takes.
    /// The others need no limit: each closes something that one of these opened, and a
    /// removal must never be refused for a limit.
    pub fn counted(&self) -> Option<Counted> {
        match self {
            Self::RenewKeys { .. } => Some(Counted::ForTheAuthor),
            Self::Add { .. }
            | Self::Invite { .. }
            | Self::ChangeRole {
                to: Role::Manager, ..
            } => Some(Counted::ForTheHousehold),
            Self::Found { .. }
            | Self::CancelInvitation { .. }
            | Self::Join { .. }
            | Self::ChangeRole {
                to: Role::Member, ..
            }
            | Self::Remove { .. } => None,
        }
    }
}

impl Entry {
    fn to_bytes(&self) -> Vec<u8> {
        postcard::to_extend(self, vec![FORMAT]).expect("plain values always have a form")
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self, Refused> {
        let rest = match bytes {
            [FORMAT, rest @ ..] => rest,
            [newer, ..] if *newer > FORMAT => return Err(Refused::TooNew),
            _ => return Err(Refused::Broken),
        };
        let entry: Self = postcard::from_bytes(rest).map_err(|_| Refused::Broken)?;
        // Refuses bytes left over, and a number written longer than needed: each
        // entry has one form. This also bounds its size, as no field has a length
        // of its own choice.
        if entry.to_bytes() != bytes {
            return Err(Refused::Broken);
        }
        Ok(entry)
    }

    fn sign(&self, with: &MemberSecret, second: Option<&crypto::Signing>) -> SignedEntry {
        let entry = self.to_bytes();
        SignedEntry {
            signature: with.signing().sign(SIGN_PURPOSE, &entry),
            second: second.map(|key| key.sign(SECOND_PURPOSE, &entry)),
            entry,
        }
    }
}

impl SignedEntry {
    /// What it says. Nothing of it is checked but the form.
    pub fn read(&self) -> Result<Entry, Refused> {
        Entry::from_bytes(&self.entry)
    }

    fn fingerprint(&self) -> [u8; 32] {
        crypto::fingerprint(FINGERPRINT_PURPOSE, &self.entry)
    }

    /// Whether the holders of these keys signed it, and nobody else.
    fn check_signed(&self, by: &Public, second: Option<&Public>) -> Result<(), Refused> {
        let check = |by: &Public, purpose, signature| {
            crypto::verify(&by.sign, purpose, &self.entry, signature).map_err(|_| Refused::Broken)
        };
        match (second, &self.second) {
            (None, None) => {}
            (Some(by), Some(signature)) => check(by, SECOND_PURPOSE, signature)?,
            _ => return Err(Refused::Broken),
        }
        check(by, SIGN_PURPOSE, &self.signature)
    }

    /// Only whether there are as many as there must be.
    #[cfg(any(test, feature = "server"))]
    fn count_signatures(&self, _by: &Public, second: Option<&Public>) -> Result<(), Refused> {
        if self.second.is_some() == second.is_some() {
            Ok(())
        } else {
            Err(Refused::Broken)
        }
    }
}

impl Roster {
    /// A new household with its first manager. `key` is its first key, number 1.
    pub(crate) fn found(
        household: Id,
        member: Id,
        secret: &MemberSecret,
        key: &HouseholdKey,
    ) -> Result<(Self, SignedEntry), Refused> {
        let entry = Entry {
            household,
            number: 1,
            previous: NONE_BEFORE,
            by: member,
            change: RosterChange::Found {
                member,
                public: secret.public(),
            },
            key: Some(notice(key)),
        };
        let signed = entry.sign(secret, None);
        let roster = Self::begin(&signed, SignedEntry::check_signed)?;
        Ok((roster, signed))
    }

    /// The list that these entries make, every one checked again. The first must
    /// be the one that the device knows its household by, and the entry of `since`
    /// must be there.
    pub fn read(entries: &[SignedEntry], anchor: &Anchor, since: &Place) -> Result<Self, Refused> {
        let first = entries.first().ok_or(Refused::Broken)?;
        if first.fingerprint() != anchor.0 {
            return Err(Refused::Broken);
        }
        let roster = Self::build(entries, SignedEntry::check_signed)?;
        if !roster.holds(since) {
            return Err(Refused::OtherList);
        }
        Ok(roster)
    }

    /// The list that the server stored, whose signatures it checked when it took
    /// each entry. All the other rules are applied again.
    ///
    /// Never for a device: it gets the list from the server, which could then
    /// invent members and keys. That is why it is not compiled for browsers.
    #[cfg(any(test, feature = "server"))]
    pub fn from_checked(entries: &[SignedEntry]) -> Result<Self, Refused> {
        Self::build(entries, SignedEntry::count_signatures)
    }

    /// Adds an entry at the end, or leaves everything as it was.
    pub fn accept(&mut self, signed: &SignedEntry) -> Result<(), Refused> {
        self.add(signed, SignedEntry::check_signed)
    }

    /// An entry for this change. `key` is the new household key, if it brings one.
    /// `RenewKeys` and `Join` need two secrets: `renew` and `join` write them.
    pub(crate) fn write(
        &self,
        by: Id,
        change: RosterChange,
        key: Option<&HouseholdKey>,
        secret: &MemberSecret,
    ) -> Result<SignedEntry, Refused> {
        self.write_signed(by, change, key, secret, None)
    }

    /// An entry that gives `by` the keys of `new` instead of those of `present`,
    /// with the new household key that this brings.
    pub(crate) fn renew(
        &self,
        by: Id,
        key: &HouseholdKey,
        present: &MemberSecret,
        new: &MemberSecret,
    ) -> Result<SignedEntry, Refused> {
        let public = new.public();
        let change = RosterChange::RenewKeys { public };
        self.write_signed(by, change, Some(key), present, Some(new.signing()))
    }

    /// An entry with which the holder of a link comes in as `member`: the one
    /// that the invitation names, or else a new identifier. With the new household
    /// key that this brings.
    pub(crate) fn join(
        &self,
        invitation: Id,
        member: Id,
        key: &HouseholdKey,
        secret: &MemberSecret,
        link: &LinkSecret,
    ) -> Result<SignedEntry, Refused> {
        let change = RosterChange::Join {
            invitation,
            member,
            public: secret.public(),
        };
        self.write_signed(member, change, Some(key), secret, Some(link.signing()))
    }

    fn write_signed(
        &self,
        by: Id,
        change: RosterChange,
        key: Option<&HouseholdKey>,
        secret: &MemberSecret,
        second: Option<&crypto::Signing>,
    ) -> Result<SignedEntry, Refused> {
        let entry = Entry {
            household: self.household,
            number: self.next_number()?,
            previous: self.end(),
            by,
            change,
            key: key.map(notice),
        };
        let signed = entry.sign(secret, second);
        self.check(&signed, SignedEntry::check_signed)?;
        Ok(signed)
    }

    pub fn household(&self) -> Id {
        self.household
    }

    /// Everyone who was ever a member, in the order in which they came.
    pub fn everyone(&self) -> Vec<Id> {
        self.members.iter().map(|member| member.id).collect()
    }

    /// The present members.
    pub fn people(&self) -> Vec<Person> {
        self.now().people()
    }

    /// Those who were removed. What they did stays.
    pub fn former(&self) -> Vec<Id> {
        let removed = self
            .members
            .iter()
            .filter(|member| member.removed.is_some());
        removed.map(|member| member.id).collect()
    }

    /// A member as they are now, or as they were just before their removal.
    pub fn last_of(&self, id: Id) -> Option<Person> {
        let member = self.members.iter().find(|member| member.id == id)?;
        let last = member.removed.map_or(self.number, |removed| removed - 1);
        member.at(last)
    }

    /// The keys of a present member with a login.
    pub fn public_of(&self, id: Id) -> Option<&Public> {
        self.now().public_of(id)
    }

    /// All the keys that someone ever had in this list, if they were ever in it.
    pub(crate) fn every_public_of(&self, id: Id) -> impl Iterator<Item = &Public> {
        let member = self.members.iter().filter(move |member| member.id == id);
        member.flat_map(|member| member.keys.iter().map(|(_, public)| public))
    }

    /// The open ones, also those that have expired.
    pub fn invitations(&self) -> Vec<&Invitation> {
        let open = self.invited.iter().filter(|invited| invited.open);
        open.map(|invited| &invited.invitation).collect()
    }

    /// One that is open or was ever.
    pub(crate) fn any_invitation(&self, id: Id) -> Option<&Invitation> {
        let mut all = self.invited.iter().map(|invited| &invited.invitation);
        all.find(|invitation| invitation.id == id)
    }

    /// The present household key.
    pub fn key(&self) -> &KeyNotice {
        self.notices
            .last()
            .expect("the founding announced the first")
    }

    /// Every household key from number 1 on, as `KeyRing::open` needs them.
    pub fn notices(&self) -> &[KeyNotice] {
        &self.notices
    }

    pub fn anchor(&self) -> Anchor {
        Anchor(self.fingerprints[0])
    }

    /// The last entry, for what is made now.
    pub fn place(&self) -> Place {
        Place {
            number: self.number,
            fingerprint: self.end(),
        }
    }

    /// Whether this list has the entry that `place` names.
    pub fn holds(&self, place: &Place) -> bool {
        let known = place.number.checked_sub(1).and_then(|before| {
            let place = usize::try_from(before).ok()?;
            self.fingerprints.get(place)
        });
        known == Some(&place.fingerprint)
    }

    /// The number of the last entry.
    pub fn number(&self) -> u32 {
        self.number
    }

    /// The members right after entry `number`. `None` if there is no such entry.
    pub fn at(&self, number: u32) -> Option<View<'_>> {
        (1..=self.number).contains(&number).then_some(View {
            roster: self,
            number,
        })
    }

    /// Whether this holds all that `known` does, in the same places. A device
    /// refuses a list that does not go on from the one it knows.
    pub fn continues(&self, known: &Roster) -> bool {
        self.fingerprints.starts_with(&known.fingerprints)
    }

    /// Opens so many invitations at once, which nobody can use, as each has the same
    /// keys.
    #[cfg(test)]
    pub(crate) fn fill(&mut self, count: u8, by: Id, public: &Public, expires_at: i64) {
        self.invited.extend((0..count).map(|number| Invited {
            invitation: Invitation {
                id: Id::from_bytes([[number; 8], [0xff; 8]].concat().try_into().unwrap()),
                by,
                to: None,
                public: public.clone(),
                expires_at,
            },
            open: true,
        }));
    }

    /// Entry `number`, or a place that no list has.
    #[cfg(test)]
    pub(crate) fn place_of(&self, number: u32) -> Place {
        let place = usize::try_from(number).unwrap().wrapping_sub(1);
        Place {
            number,
            fingerprint: self.fingerprints.get(place).copied().unwrap_or_default(),
        }
    }

    fn now(&self) -> View<'_> {
        View {
            roster: self,
            number: self.number,
        }
    }

    /// The fingerprint of the last entry.
    fn end(&self) -> [u8; 32] {
        self.fingerprints.last().copied().unwrap_or(NONE_BEFORE)
    }

    fn next_number(&self) -> Result<u32, Refused> {
        self.number.checked_add(1).ok_or(Refused::Broken)
    }

    fn build(entries: &[SignedEntry], check_signed: CheckSigned) -> Result<Self, Refused> {
        let (first, rest) = entries.split_first().ok_or(Refused::Broken)?;
        let mut roster = Self::begin(first, check_signed)?;
        for entry in rest {
            roster.add(entry, check_signed)?;
        }
        Ok(roster)
    }

    fn add(&mut self, signed: &SignedEntry, check_signed: CheckSigned) -> Result<(), Refused> {
        let entry = self.check(signed, check_signed)?;
        self.apply(entry, signed.fingerprint());
        Ok(())
    }

    /// The list with nothing but its first entry.
    fn begin(signed: &SignedEntry, check_signed: CheckSigned) -> Result<Self, Refused> {
        let entry = signed.read()?;
        let RosterChange::Found { member, public } = &entry.change else {
            return Err(Refused::Broken);
        };
        let sound = entry.number == 1
            && entry.previous == NONE_BEFORE
            && entry.by == *member
            && entry.key.is_some_and(|key| key.number == 1)
            && !is_zeros(entry.household)
            && !is_zeros(*member);
        if !sound {
            return Err(Refused::Broken);
        }
        check_usable(public)?;
        check_signed(signed, public, None)?;
        let mut roster = Self {
            household: entry.household,
            number: 0,
            fingerprints: Vec::new(),
            notices: Vec::new(),
            announced: Vec::new(),
            members: Vec::new(),
            invited: Vec::new(),
        };
        roster.apply(entry, signed.fingerprint());
        Ok(roster)
    }

    /// Everything that has to hold for an entry to come next. The signatures are
    /// checked as soon as it is known whose they must be, so that nothing more
    /// is told to someone who only says who they are.
    fn check(&self, signed: &SignedEntry, check_signed: CheckSigned) -> Result<Entry, Refused> {
        let entry = signed.read()?;
        if entry.household != self.household {
            return Err(Refused::Broken);
        }
        if entry.number != self.next_number()? || entry.previous != self.end() {
            return Err(Refused::OutOfDate);
        }
        let (author, second) = self.signers(&entry)?;
        check_signed(signed, author, second)?;
        if let Some(action) = action(&entry.change) {
            may(entry.by, &action, &self.people()).map_err(Refused::NotAllowed)?;
        }
        self.check_key(&entry)?;
        self.check_change(&entry)?;
        Ok(entry)
    }

    /// Whose signatures an entry must have.
    fn signers<'a>(
        &'a self,
        entry: &'a Entry,
    ) -> Result<(&'a Public, Option<&'a Public>), Refused> {
        match &entry.change {
            RosterChange::Found { .. } => Err(Refused::Broken),
            RosterChange::Join {
                invitation, public, ..
            } => {
                // A link that was used or cancelled lets nobody in any more.
                let invitation = self
                    .invitation(*invitation)
                    .ok_or(Refused::NotAllowed(Refusal::NotAMember))?;
                Ok((public, Some(&invitation.public)))
            }
            RosterChange::RenewKeys { public } => Ok((self.author(entry.by)?, Some(public))),
            RosterChange::Add { .. }
            | RosterChange::Invite { .. }
            | RosterChange::CancelInvitation { .. }
            | RosterChange::ChangeRole { .. }
            | RosterChange::Remove { .. } => Ok((self.author(entry.by)?, None)),
        }
    }

    /// The keys of someone who may sign at all: a present member with a login.
    fn author(&self, by: Id) -> Result<&Public, Refused> {
        if !self.people().iter().any(|person| person.id == by) {
            return Err(Refused::NotAllowed(Refusal::NotAMember));
        }
        self.public_of(by)
            .ok_or(Refused::NotAllowed(Refusal::NoLogin))
    }

    /// A change comes with the next household key, or with none.
    fn check_key(&self, entry: &Entry) -> Result<(), Refused> {
        let brings_a_key = entry.change.brings_a_key();
        let sound = match entry.key {
            None => !brings_a_key,
            Some(key) => {
                brings_a_key
                    && Some(key.number) == self.key().number.checked_add(1)
                    && !self
                        .notices
                        .iter()
                        .any(|earlier| earlier.fingerprint == key.fingerprint)
            }
        };
        if sound { Ok(()) } else { Err(Refused::Broken) }
    }

    /// What has to hold besides the permission.
    fn check_change(&self, entry: &Entry) -> Result<(), Refused> {
        let sound = match &entry.change {
            RosterChange::Found { .. } => false,
            RosterChange::Add { member } => self.is_new(*member),
            RosterChange::Invite {
                invitation, public, ..
            } => {
                check_usable(public)?;
                self.is_new(*invitation) && self.is_unknown(public)
            }
            RosterChange::CancelInvitation { invitation } => self.invitation(*invitation).is_some(),
            RosterChange::Join {
                invitation,
                member,
                public,
            } => {
                check_usable(public)?;
                entry.by == *member
                    && self.is_invited(*member, *invitation)
                    && self.is_unknown(public)
            }
            // The same role once more would be a change that closes nothing, and that
            // no limit counts.
            RosterChange::ChangeRole { of, to } => {
                let mut people = self.people().into_iter();
                people.any(|person| person.id == *of && person.role != *to)
            }
            // The author makes the next key. Who removed themself would have the
            // key that is meant to keep them out.
            RosterChange::Remove { of } => entry.by != *of,
            RosterChange::RenewKeys { public } => {
                check_usable(public)?;
                self.is_unknown(public)
            }
        };
        if sound { Ok(()) } else { Err(Refused::Broken) }
    }

    /// Whether this invitation is for `member`: the one it names, as long as
    /// they have no login, or else someone new.
    fn is_invited(&self, member: Id, invitation: Id) -> bool {
        match self.invitation(invitation).map(|invitation| invitation.to) {
            None => false,
            Some(None) => self.is_new(member),
            Some(Some(to)) => {
                to == member
                    && self
                        .people()
                        .iter()
                        .any(|person| person.id == member && !person.login)
            }
        }
    }

    fn invitation(&self, id: Id) -> Option<&Invitation> {
        self.invitations().into_iter().find(|open| open.id == id)
    }

    /// Whether no member and no invitation ever had this identifier. Both are
    /// what a household key is locked for, so they never share one.
    fn is_new(&self, id: Id) -> bool {
        !is_zeros(id)
            && !self.members.iter().any(|member| member.id == id)
            && !self
                .invited
                .iter()
                .any(|invited| invited.invitation.id == id)
    }

    /// Whether neither half of these keys was ever announced, by anyone. Nobody
    /// can take half of another's keys that way.
    fn is_unknown(&self, public: &Public) -> bool {
        let of_members = self.members.iter().flat_map(|member| &member.keys);
        let of_links = self
            .invited
            .iter()
            .map(|invited| &invited.invitation.public);
        !of_members
            .map(|(_, public)| public)
            .chain(of_links)
            .any(|known| known.sign == public.sign || known.receive == public.receive)
    }

    /// Makes a change that was checked.
    fn apply(&mut self, entry: Entry, fingerprint: [u8; 32]) {
        let number = entry.number;
        self.number = number;
        self.fingerprints.push(fingerprint);
        if let Some(key) = entry.key {
            self.notices.push(key);
            self.announced.push(number);
        }
        match entry.change {
            RosterChange::Found { member, public } => {
                self.list(member, Role::Manager, Some(public));
            }
            RosterChange::Add { member } => self.list(member, Role::Member, None),
            RosterChange::Invite {
                invitation,
                to,
                public,
                expires_at,
            } => self.invited.push(Invited {
                invitation: Invitation {
                    id: invitation,
                    by: entry.by,
                    to,
                    public,
                    expires_at,
                },
                open: true,
            }),
            RosterChange::CancelInvitation { invitation } => {
                self.close(|open| open.id == invitation);
            }
            RosterChange::Join {
                invitation,
                member,
                public,
            } => {
                // Also any other link for the same member, who has a login now.
                self.close(|open| open.id == invitation || open.to == Some(member));
                match self.listed(member) {
                    Some(listed) => listed.keys.push((number, public)),
                    None => self.list(member, Role::Member, Some(public)),
                }
            }
            RosterChange::ChangeRole { of, to } => {
                // They could come back with one, or let someone in, after losing the
                // right to.
                if to == Role::Member {
                    self.close(|open| open.by == of);
                }
                if let Some(listed) = self.listed(of) {
                    listed.roles.push((number, to));
                }
            }
            RosterChange::Remove { of } => {
                self.close(|open| open.by == of || open.to == Some(of));
                if let Some(listed) = self.listed(of) {
                    listed.removed = Some(number);
                }
            }
            RosterChange::RenewKeys { public } => {
                // A lost device may hold the links that it made.
                self.close(|open| open.by == entry.by);
                if let Some(listed) = self.listed(entry.by) {
                    listed.keys.push((number, public));
                }
            }
        }
    }

    /// Puts someone new on the list, from the last entry on.
    fn list(&mut self, id: Id, role: Role, public: Option<Public>) {
        self.members.push(Listed {
            id,
            roles: vec![(self.number, role)],
            keys: public
                .map(|public| (self.number, public))
                .into_iter()
                .collect(),
            removed: None,
        });
    }

    fn listed(&mut self, id: Id) -> Option<&mut Listed> {
        self.members.iter_mut().find(|member| member.id == id)
    }

    /// Closes the open invitations that this picks.
    fn close(&mut self, picks: impl Fn(&Invitation) -> bool) {
        for invited in &mut self.invited {
            invited.open &= !picks(&invited.invitation);
        }
    }
}

impl Listed {
    /// The member right after entry `number`, if they were here.
    fn at(&self, number: u32) -> Option<Person> {
        if self.removed.is_some_and(|removed| removed <= number) {
            return None;
        }
        Some(Person {
            id: self.id,
            role: *latest(&self.roles, number)?,
            login: latest(&self.keys, number).is_some(),
        })
    }
}

impl<'a> View<'a> {
    pub fn people(&self) -> Vec<Person> {
        let members = self.roster.members.iter();
        members
            .filter_map(|member| member.at(self.number))
            .collect()
    }

    /// The keys of a member who was here and had a login.
    pub fn public_of(&self, id: Id) -> Option<&'a Public> {
        let member = self.roster.members.iter().find(|member| member.id == id)?;
        member.at(self.number)?;
        latest(&member.keys, self.number)
    }

    /// The household key of then.
    pub fn key(&self) -> &'a KeyNotice {
        let announced = self.roster.announced.iter().zip(&self.roster.notices);
        announced
            .take_while(|(since, _)| **since <= self.number)
            .last()
            .map(|(_, notice)| notice)
            .expect("the founding announced the first")
    }
}

/// What held right after entry `number`, of what each came with an entry.
fn latest<T>(since: &[(u32, T)], number: u32) -> Option<&T> {
    let held = since.iter().rev().find(|(from, _)| *from <= number);
    held.map(|(_, value)| value)
}

/// What has to be allowed for a change to be made. Whoever founds or joins is
/// not a member yet: their signatures decide.
fn action(change: &RosterChange) -> Option<Action> {
    match *change {
        RosterChange::Found { .. } | RosterChange::Join { .. } => None,
        RosterChange::Add { .. } => Some(Action::AddMember),
        RosterChange::Invite { to, .. } => Some(Action::Invite { to }),
        RosterChange::CancelInvitation { .. } => Some(Action::CancelInvitation),
        RosterChange::ChangeRole { of, to } => Some(Action::ChangeRole { of, to }),
        RosterChange::Remove { of } => Some(Action::Remove { of }),
        RosterChange::RenewKeys { .. } => Some(Action::RenewKeys),
    }
}

fn notice(key: &HouseholdKey) -> KeyNotice {
    KeyNotice {
        number: key.number(),
        fingerprint: key.fingerprint(),
    }
}

/// Each new household key is locked to every member and open invitation, so one
/// key that nothing can be locked to would stop all removals.
fn check_usable(public: &Public) -> Result<(), Refused> {
    public.check_usable().map_err(|_| Refused::Broken)
}

/// Zeros stand for an identifier that could not be read.
fn is_zeros(id: Id) -> bool {
    *id.as_bytes() == [0; 16]
}

#[cfg(test)]
mod tests;
