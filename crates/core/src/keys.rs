//! A member's keys, a link's keys and the household's keys.
//!
//! What a household writes is sealed with its key. The key is locked to each
//! member, and to each open invitation. A new one is made when someone loses
//! access, and the one before it is sealed with it, so that the newest leads to
//! all of them and never the other way.
//!
//! Whoever makes a key can keep it from the others: announce one and lock
//! another. So the next can be made by someone who lacks it. It then seals an
//! earlier one, and only what was written with the lost key stays closed.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::fmt;

use rand_core::CryptoRng;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::Id;
use crate::crypto::{
    self, Receiving, ReceivingPublic, Secret, Signing, SigningPublic, Unreadable, UnusableKey,
};

const FINGERPRINT_PURPOSE: &str = "ritournelle/v1/household-key";
const LOCK_PURPOSE: &str = "ritournelle/v1/household-key-lock";
const OLDER_PURPOSE: &str = "ritournelle/v1/older-household-key";

/// The public halves of a member's or a link's keys. Its form, and that of
/// `KeyNotice`, is part of the signed list of members: never change them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Public {
    pub sign: SigningPublic,
    pub receive: ReceivingPublic,
}

impl Public {
    /// Whether signatures can fit them and something can be locked to them.
    pub(crate) fn check_usable(&self) -> Result<(), UnusableKey> {
        self.sign.check_usable()?;
        self.receive.check_usable()
    }
}

/// A secret and the key pairs made from it. They are kept, as making them again
/// at each use would be slow. All of them are wiped when dropped.
struct Pairs {
    secret: Secret,
    signing: Signing,
    receiving: Receiving,
}

impl Pairs {
    fn new(secret: Secret, signing_purpose: &str, receiving_purpose: &str) -> Self {
        let signing = Signing::new(&secret.derive(signing_purpose));
        let receiving = Receiving::new(&secret.derive(receiving_purpose));
        Self {
            secret,
            signing,
            receiving,
        }
    }

    fn public(&self) -> Public {
        Public {
            sign: self.signing.public(),
            receive: self.receiving.public(),
        }
    }
}

/// Thirty-two secret bytes that stand for two key pairs. Each kind has its own
/// purposes, so that the same bytes give other keys for another kind.
macro_rules! key_pairs {
    ($(#[$doc:meta])* $name:ident, $signing:literal, $receiving:literal) => {
        $(#[$doc])*
        pub struct $name(Pairs);

        impl $name {
            pub fn random(rng: &mut impl CryptoRng) -> Self {
                Self::from_secret(Secret::random(rng))
            }

            pub fn public(&self) -> Public {
                self.0.public()
            }

            pub fn signing(&self) -> &Signing {
                &self.0.signing
            }

            pub fn receiving(&self) -> &Receiving {
                &self.0.receiving
            }

            /// The secret, to lock it for those who may have it. Never to log,
            /// store as it is or compare.
            #[cfg_attr(not(test), allow(dead_code, reason = "a link's are for the modules to come"))]
            pub(crate) fn to_bytes(&self) -> &[u8; 32] {
                self.0.secret.expose()
            }

            /// Reads the secret out of what was opened.
            #[cfg_attr(not(test), allow(dead_code, reason = "a link's are for the modules to come"))]
            pub(crate) fn from_slice(bytes: &[u8]) -> Result<Self, Unreadable> {
                Secret::from_slice(bytes).map(Self::from_secret)
            }

            fn from_secret(secret: Secret) -> Self {
                Self(Pairs::new(secret, $signing, $receiving))
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(stringify!($name))
            }
        }
    };
}

key_pairs!(
    /// What a member with a login signs and unlocks with.
    MemberSecret,
    "ritournelle/v1/member-signing",
    "ritournelle/v1/member-receiving"
);
key_pairs!(
    /// What the secret in an invitation link signs and unlocks with.
    LinkSecret,
    "ritournelle/v1/link-signing",
    "ritournelle/v1/link-receiving"
);

/// One of the keys that a household seals its content with. The first is
/// number 1.
pub struct HouseholdKey {
    number: u32,
    secret: Secret,
}

/// What the signed list of members says about the present key, so that no
/// device takes another for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyNotice {
    pub number: u32,
    pub fingerprint: [u8; 32],
}

/// The length of what `HouseholdKey::lock_for` gives.
pub const LOCK: usize = crypto::locked_length(32);

/// Key number `number`, sealed with the later one `sealed_with`. The server
/// keeps it. The order of the fields is part of the messages in `wire`: never
/// change it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Older {
    pub number: u32,
    pub sealed_with: u32,
    pub sealed: Vec<u8>,
}

/// The keys of a household up to the newest, as far as they can be reached.
pub struct KeyRing {
    /// By their numbers.
    older: BTreeMap<u32, HouseholdKey>,
    newest: HouseholdKey,
}

impl fmt::Debug for HouseholdKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("HouseholdKey")
    }
}

impl fmt::Debug for KeyRing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("KeyRing")
    }
}

impl Older {
    /// Whether the sealed bytes are as long as those that `after` gives.
    pub fn has_a_right_size(&self) -> bool {
        self.sealed.len() == crypto::sealed_length(32)
    }
}

impl HouseholdKey {
    pub fn first(rng: &mut impl CryptoRng) -> Self {
        Self {
            number: 1,
            secret: Secret::random(rng),
        }
    }

    /// The new key that comes after `announced`, the present one of the signed
    /// list, and this key sealed with it. This is the newest key that the caller
    /// has: the present one, or an earlier one if they did not get that.
    ///
    /// `None` if there is no number left, or if the list does not announce this
    /// key where it says what the present one is.
    pub fn after(
        &self,
        household: Id,
        announced: &KeyNotice,
        rng: &mut impl CryptoRng,
    ) -> Option<(HouseholdKey, Older)> {
        if self.number >= announced.number {
            self.check_announced(announced).ok()?;
        }
        let next = HouseholdKey {
            number: announced.number.checked_add(1)?,
            secret: Secret::random(rng),
        };
        let about = older_about(household, self.number, next.number);
        let older = Older {
            number: self.number,
            sealed_with: next.number,
            sealed: crypto::seal(
                &next.secret,
                OLDER_PURPOSE,
                &about,
                self.secret.expose(),
                rng,
            ),
        };
        Some((next, older))
    }

    pub fn number(&self) -> u32 {
        self.number
    }

    /// Names this key without telling anything about it.
    pub fn fingerprint(&self) -> [u8; 32] {
        crypto::fingerprint(FINGERPRINT_PURPOSE, self.secret.expose())
    }

    /// Locks this key to a member or an invitation, `holder`.
    pub fn lock_for(
        &self,
        household: Id,
        holder: Id,
        to: &Public,
        rng: &mut impl CryptoRng,
    ) -> Result<Vec<u8>, UnusableKey> {
        let about = lock_about(household, holder, self.number);
        crypto::lock_to(&to.receive, LOCK_PURPOSE, &about, self.secret.expose(), rng)
    }

    /// Opens what `lock_for` made. A lock does not say who made it, and the
    /// server could lock a key of its own: only the key that `expected`, from
    /// the signed list, announces is taken.
    pub fn unlock(
        household: Id,
        holder: Id,
        with: &Receiving,
        locked: &[u8],
        expected: &KeyNotice,
    ) -> Result<HouseholdKey, Unreadable> {
        if expected.number == 0 {
            return Err(Unreadable);
        }
        let about = lock_about(household, holder, expected.number);
        let opened = crypto::unlock(with, LOCK_PURPOSE, &about, locked)?;
        let key = HouseholdKey {
            number: expected.number,
            secret: Secret::from_slice(&opened)?,
        };
        key.check_announced(expected)?;
        Ok(key)
    }

    /// Seals content of the household. Its purpose is one of the caller's own.
    pub(crate) fn seal(
        &self,
        purpose: &str,
        about: &[u8],
        content: &[u8],
        rng: &mut impl CryptoRng,
    ) -> Vec<u8> {
        crypto::seal(&self.secret, purpose, about, content, rng)
    }

    /// Opens what `seal` made.
    pub(crate) fn open(
        &self,
        purpose: &str,
        about: &[u8],
        sealed: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, Unreadable> {
        crypto::open(&self.secret, purpose, about, sealed)
    }

    /// Whether this is the key that the signed list announces.
    pub(crate) fn check_announced(&self, notice: &KeyNotice) -> Result<(), Unreadable> {
        // Fingerprints are public, so comparing them this way gives nothing away.
        if notice.number != self.number || notice.fingerprint != self.fingerprint() {
            return Err(Unreadable);
        }
        Ok(())
    }

    /// A key that was sealed with this one.
    fn open_older(&self, household: Id, older: &Older) -> Result<HouseholdKey, Unreadable> {
        let about = older_about(household, older.number, self.number);
        let opened = crypto::open(&self.secret, OLDER_PURPOSE, &about, &older.sealed)?;
        Ok(HouseholdKey {
            number: older.number,
            secret: Secret::from_slice(&opened)?,
        })
    }
}

impl KeyRing {
    /// Opens the older keys, from the newest down. They come in any order, and
    /// one may be sealed several times: the first that is right is taken. What
    /// cannot be reached is left out, and `missing` names it.
    ///
    /// `notices` is what the signed list says of every key from 1 to the
    /// newest, in order. Only keys that it announces are taken: whoever holds
    /// one key could otherwise seal false keys before it.
    pub fn open(
        household: Id,
        newest: HouseholdKey,
        older: &[Older],
        notices: &[KeyNotice],
    ) -> Result<KeyRing, Unreadable> {
        let present = notices.last().ok_or(Unreadable)?;
        if u32::try_from(notices.len()).ok() != Some(newest.number) {
            return Err(Unreadable);
        }
        newest.check_announced(present)?;
        let mut ring = KeyRing {
            older: BTreeMap::new(),
            newest,
        };
        // A key is sealed with a later one. In this order, whatever leads to
        // a key was tried before it is needed, and each sealed one is looked at
        // once.
        let mut sorted: Vec<&Older> = older.iter().collect();
        sorted.sort_by_key(|older| Reverse(older.sealed_with));
        for older in sorted {
            if let Some(key) = ring.reach(household, older, notices) {
                ring.older.insert(key.number, key);
            }
        }
        Ok(ring)
    }

    /// The key in `older`, if it is still needed, opens and is the announced one.
    fn reach(&self, household: Id, older: &Older, notices: &[KeyNotice]) -> Option<HouseholdKey> {
        // Not a second time, which would only cost time.
        if self.get(older.number).is_some() {
            return None;
        }
        let place = usize::try_from(older.number.checked_sub(1)?).ok()?;
        let notice = notices.get(place)?;
        let with = self.get(older.sealed_with)?;
        let key = with.open_older(household, older).ok()?;
        key.check_announced(notice).ok()?;
        Some(key)
    }

    pub fn get(&self, number: u32) -> Option<&HouseholdKey> {
        if number == self.newest.number {
            return Some(&self.newest);
        }
        self.older.get(&number)
    }

    pub fn newest(&self) -> &HouseholdKey {
        &self.newest
    }

    /// The numbers of the announced keys that are not here. What was written
    /// with them does not open.
    pub fn missing(&self) -> Vec<u32> {
        let announced = 1..self.newest.number;
        let missing = announced.filter(|number| !self.older.contains_key(number));
        missing.collect()
    }
}

/// What a lock belongs to. Each part has one length, so that none runs into the
/// next.
fn lock_about(household: Id, holder: Id, number: u32) -> Vec<u8> {
    let number = number.to_be_bytes();
    [&household.as_bytes()[..], holder.as_bytes(), &number].concat()
}

/// What a sealed older key belongs to: the household, its number and the one
/// that sealed it. Each has one length.
fn older_about(household: Id, number: u32, sealed_with: u32) -> Vec<u8> {
    let numbers = [number.to_be_bytes(), sealed_with.to_be_bytes()].concat();
    [&household.as_bytes()[..], &numbers].concat()
}

#[cfg(test)]
mod tests;
