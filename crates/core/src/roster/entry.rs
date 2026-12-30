//! One change of the signed list of members: its form, its signatures and what it is.
//! Which changes may follow which is in the module above.

use serde::{Deserialize, Serialize};

use super::Refused;
use crate::crypto::{self, Signature};
use crate::form;
use crate::keys::{KeyNotice, MemberSecret, Public};
use crate::{Id, Role};

pub(super) const SIGN_PURPOSE: &str = "ritournelle/v1/roster-entry";
pub(super) const SECOND_PURPOSE: &str = "ritournelle/v1/roster-entry-second";
const FINGERPRINT_PURPOSE: &str = "ritournelle/v1/roster-entry-name";

/// The number that the bytes of an entry begin with. A new kind of change takes
/// the next one, and so does a new role, so that an older device says that it is too
/// old for the list and not that the list is damaged.
///
/// It stands for more than the form: every rule that decides whether an entry is
/// taken is part of it, in `roster` and in `permission`. Everyone reads the whole list
/// again each time. A rule that refused later what it allowed before would make a list
/// unreadable for good, and one that differs between two versions would split a
/// household.
///
/// `TooNew` is told before any signature is checked, so a dishonest server can claim
/// it. It gains nothing but to stop a device, which it can do anyway. An app must not
/// answer it by getting itself from another place than usual.
pub(super) const FORMAT: u8 = 1;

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
    pub(super) fn to_bytes(&self) -> Vec<u8> {
        form::write(FORMAT, self)
    }

    /// Each entry has one form. This also bounds its size, as no field has a length of
    /// its own choice.
    fn from_bytes(bytes: &[u8]) -> Result<Self, Refused> {
        Ok(form::read(FORMAT, bytes)?)
    }

    pub(super) fn sign(
        &self,
        with: &MemberSecret,
        second: Option<&crypto::Signing>,
    ) -> SignedEntry {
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

    pub(crate) fn fingerprint(&self) -> [u8; 32] {
        crypto::fingerprint(FINGERPRINT_PURPOSE, &self.entry)
    }

    /// Whether the holders of these keys signed it, and nobody else.
    pub(super) fn check_signed(&self, by: &Public, second: Option<&Public>) -> Result<(), Refused> {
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
    pub(super) fn count_signatures(
        &self,
        _by: &Public,
        second: Option<&Public>,
    ) -> Result<(), Refused> {
        if self.second.is_some() == second.is_some() {
            Ok(())
        } else {
            Err(Refused::Broken)
        }
    }
}
