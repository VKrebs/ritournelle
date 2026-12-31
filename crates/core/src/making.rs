//! Making a whole change of the list of members: the signed entry, and everything
//! that has to be sent with it. What the server asks for is in `wire`, and what is
//! made here always passes that.
//!
//! There is one way to make each change, so that none goes out without the new
//! household key that it needs, or with that key locked for too few or too many.

use rand_core::CryptoRng;

use crate::device::Seen;
use crate::household::{Change, Household, Present, Rejected, present_key};
use crate::keys::{HouseholdKey, KeyRing, LinkSecret, MemberSecret};
use crate::record::Profile;
use crate::roster::{Refused, Roster, RosterChange};
use crate::wire::{INVITATION_TIME, Submitted, check_room, holders};
use crate::{Id, Role};

/// What someone wants to change. New identifiers and secrets come from the caller.
#[derive(Debug)]
pub enum Wanted<'a> {
    /// A member by name only, without a login.
    Add {
        member: Id,
        profile: Profile,
    },
    /// Someone new, or `to`. It can be used for 7 days.
    Invite {
        invitation: Id,
        to: Option<Id>,
        link: &'a LinkSecret,
    },
    CancelInvitation {
        invitation: Id,
    },
    /// The author comes in with this link.
    Join {
        invitation: Id,
        link: &'a LinkSecret,
    },
    ChangeRole {
        of: Id,
        to: Role,
    },
    /// `forget` also deletes the record of that member, with their name.
    Remove {
        of: Id,
        forget: bool,
    },
    /// Other keys for the author.
    RenewKeys {
        new: &'a MemberSecret,
    },
}

/// Why a change is not made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotMade {
    /// The rules of the list refuse it.
    List(Refused),
    /// The record that comes with it cannot be written, or the keys do not fit the
    /// list. Someone who lacks the present household key invites and adds nobody:
    /// first they make a change that brings a new one.
    Record(Rejected),
}

impl From<Refused> for NotMade {
    fn from(refused: Refused) -> Self {
        Self::List(refused)
    }
}

impl From<Rejected> for NotMade {
    fn from(rejected: Rejected) -> Self {
        Self::Record(rejected)
    }
}

impl Wanted<'_> {
    fn change(&self, by: Id, secret: &MemberSecret, now: i64) -> RosterChange {
        match *self {
            Self::Add { member, .. } => RosterChange::Add { member },
            Self::Invite {
                invitation,
                to,
                link,
            } => RosterChange::Invite {
                invitation,
                to,
                public: link.public(),
                expires_at: now.saturating_add(INVITATION_TIME),
            },
            Self::CancelInvitation { invitation } => RosterChange::CancelInvitation { invitation },
            Self::Join { invitation, .. } => RosterChange::Join {
                invitation,
                member: by,
                public: secret.public(),
            },
            Self::ChangeRole { of, to } => RosterChange::ChangeRole { of, to },
            Self::Remove { of, .. } => RosterChange::Remove { of },
            Self::RenewKeys { new } => RosterChange::RenewKeys {
                public: new.public(),
            },
        }
    }
}

impl Submitted {
    /// A new household with its first manager, and its first key, locked for them. The
    /// key is given too, to write the first records.
    pub fn found(
        household: Id,
        member: Id,
        secret: &MemberSecret,
        rng: &mut impl CryptoRng,
    ) -> Result<(Roster, KeyRing, Self), Refused> {
        let key = HouseholdKey::first(rng);
        let (roster, entry) = Roster::found(household, member, secret, &key)?;
        let founding = Self {
            entry,
            older: Vec::new(),
            // There is no invitation yet that could have expired.
            locks: lock_for_holders(&roster, &key, 0, rng)?,
            record: None,
            forget: false,
        };
        let keys = KeyRing::open(household, vec![key], &[], roster.notices());
        Ok((roster, keys.map_err(|_| Refused::Broken)?, founding))
    }

    /// The change that `by` wants, for the list and the keys that their device has
    /// just opened. For `Join`, these are the keys that the link opens, and `by` and
    /// `secret` the new ones of whoever comes in.
    ///
    /// `now` is in seconds since 1970, by the clock of the device: a new household
    /// key is not locked for an invitation that has expired.
    ///
    /// Each call makes another household key. What was sent once is sent again as it
    /// is, and not made again: see the design.
    pub fn make(
        roster: &Roster,
        keys: &KeyRing,
        by: Id,
        secret: &MemberSecret,
        wanted: &Wanted<'_>,
        now: i64,
        rng: &mut impl CryptoRng,
    ) -> Result<Self, NotMade> {
        // Also for a change that is made without the present key.
        if keys.present_notice() != roster.key() {
            return Err(Rejected::WrongKeys.into());
        }
        let household = roster.household();
        let change = wanted.change(by, secret, now);
        let (key, older) = if change.brings_a_key() {
            let (key, older) = keys.next(household, rng).ok_or(Refused::Broken)?;
            (Some(key), older)
        } else {
            (None, Vec::new())
        };
        let entry = match (wanted, &key) {
            (Wanted::RenewKeys { new }, Some(key)) => roster.renew(by, key, secret, new),
            (Wanted::Join { invitation, link }, Some(key)) => {
                roster.join(*invitation, by, key, secret, link)
            }
            _ => roster.write(by, change, key.as_ref(), secret),
        }?;
        let mut after = roster.clone();
        after.accept(&entry)?;

        let locks = match (wanted, &key) {
            (_, Some(key)) => lock_for_holders(&after, key, now, rng)?,
            (
                Wanted::Invite {
                    invitation, link, ..
                },
                None,
            ) => {
                check_room(&after, now)?;
                let present = present_key(roster, keys)?;
                let locked = present.lock_for(household, *invitation, &link.public(), rng);
                vec![(*invitation, locked.map_err(|_| Refused::Broken)?)]
            }
            _ => Vec::new(),
        };
        let record = match wanted {
            Wanted::Add { member, profile } => {
                let (of, profile) = (*member, profile.clone());
                let name = Change::Profile { of, profile };
                let none = Present::None;
                // Nobody saw a record of someone who was never here.
                let seen = Seen::default();
                Some(Household::write(
                    &after, keys, none, by, secret, &seen, name, rng,
                )?)
            }
            _ => None,
        };
        Ok(Self {
            entry,
            older,
            locks,
            record,
            forget: matches!(wanted, Wanted::Remove { forget: true, .. }),
        })
    }
}

/// A new household key for everyone who gets it.
fn lock_for_holders(
    roster: &Roster,
    key: &HouseholdKey,
    now: i64,
    rng: &mut impl CryptoRng,
) -> Result<Vec<(Id, Vec<u8>)>, Refused> {
    let mut lock = |(holder, public)| {
        let locked = key.lock_for(roster.household(), holder, public, rng);
        // The list takes no keys that nothing can be locked to.
        Ok((holder, locked.map_err(|_| Refused::Broken)?))
    };
    holders(roster, now).into_iter().map(&mut lock).collect()
}
