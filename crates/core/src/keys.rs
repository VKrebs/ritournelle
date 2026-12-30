//! A member's keys, a link's keys and the household's keys.
//!
//! What a household writes is sealed with its key. The key is locked to each
//! member, and to each open invitation. A new one is made when someone loses
//! access, and older ones are sealed with it, so that the newest leads to all of
//! them and never the other way.
//!
//! Any member can make a key, also with a changed app, and nobody else can tell
//! what it is worth before they try to open it. Whoever makes one can:
//!
//! - announce one and lock another, or lock nothing of use. So the next key can
//!   be made by someone who lacks this one. Only what was written with the lost
//!   key stays closed.
//! - seal something else in the place of the older keys. So a device uses every
//!   key that is locked for its member, not the newest alone, and whoever makes
//!   the next key seals with it as many as it takes to lead to all that they hold.
//!   Without a new key, they seal these with the present one: `mend`.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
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

/// The most older keys that are sent at once, so that a change always fits into what
/// the server takes. More are needed only after as many false ones.
pub const MOST_OLDER: usize = 50;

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

/// The keys of a household, as far as they can be reached.
pub struct KeyRing {
    /// By their numbers. There is always one.
    keys: BTreeMap<u32, HouseholdKey>,
    /// Those that a later key of the ring leads to, by an older key that was sealed
    /// rightly.
    led_to: BTreeSet<u32>,
    /// The present key by the list, which may not be among them.
    present: KeyNotice,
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
    /// Whether the sealed bytes are as long as those of a real one.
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

    pub fn number(&self) -> u32 {
        self.number
    }

    /// Names this key without telling anything about it.
    pub fn fingerprint(&self) -> [u8; 32] {
        crypto::fingerprint(FINGERPRINT_PURPOSE, self.secret.expose())
    }

    /// Locks this key to a member or an invitation, `holder`.
    pub(crate) fn lock_for(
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

    /// This key, sealed with a later one.
    fn seal_with(&self, later: &HouseholdKey, household: Id, rng: &mut impl CryptoRng) -> Older {
        let about = older_about(household, self.number, later.number);
        let secret = self.secret.expose();
        Older {
            number: self.number,
            sealed_with: later.number,
            sealed: crypto::seal(&later.secret, OLDER_PURPOSE, &about, secret, rng),
        }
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
    /// Puts together the keys that were locked for one member, `own`, and all the
    /// older ones that these lead to. Both come in any order, and one key may be
    /// sealed several times. What cannot be reached is left out, and `missing`
    /// names it. It fails only if there is no key at all.
    ///
    /// `notices` is what the signed list says of every key from 1 on, in order.
    /// Only keys that it announces are taken: whoever holds one key could
    /// otherwise seal false keys before it.
    pub fn open(
        household: Id,
        own: Vec<HouseholdKey>,
        older: &[Older],
        notices: &[KeyNotice],
    ) -> Result<KeyRing, Unreadable> {
        let present = *notices.last().ok_or(Unreadable)?;
        if u32::try_from(notices.len()).ok() != Some(present.number) {
            return Err(Unreadable);
        }
        let own = own.into_iter().filter(|key| {
            let notice = notice_of(key.number, notices);
            notice.is_some_and(|notice| key.check_announced(notice).is_ok())
        });
        let mut ring = KeyRing {
            keys: own.map(|key| (key.number, key)).collect(),
            led_to: BTreeSet::new(),
            present,
        };
        if ring.keys.is_empty() {
            return Err(Unreadable);
        }
        // A key is sealed with a later one. In this order, whatever leads to
        // a key was tried before it is needed, and each sealed one is looked at
        // once.
        let mut sorted: Vec<&Older> = older.iter().collect();
        sorted.sort_by_key(|older| Reverse(older.sealed_with));
        for older in sorted {
            if let Some(key) = ring.reach(household, older, notices) {
                ring.led_to.insert(key.number);
                ring.keys.insert(key.number, key);
            }
        }
        Ok(ring)
    }

    /// The key in `older`, if it opens and is the announced one. Also of a key that
    /// is here already: whether another leads to it counts for `next`.
    fn reach(&self, household: Id, older: &Older, notices: &[KeyNotice]) -> Option<HouseholdKey> {
        // Not a second time, which would only cost time.
        if self.led_to.contains(&older.number) || older.number >= older.sealed_with {
            return None;
        }
        let notice = notice_of(older.number, notices)?;
        let with = self.get(older.sealed_with)?;
        let key = with.open_older(household, older).ok()?;
        key.check_announced(notice).ok()?;
        Some(key)
    }

    /// The new key that comes after the present one, and older keys sealed with it:
    /// as few as lead to everything in this ring. That is the newest, and one more
    /// for each key that the others do not lead to, as someone sealed something
    /// false in its place. So whoever gets the new key reads all that the caller
    /// can read, whatever was done before.
    ///
    /// At most `MOST_OLDER`, the newest first. The rest comes with `mend`, or with the
    /// key after this one: the caller still has them.
    ///
    /// The present key itself may be missing here. `None` if there is no number
    /// left.
    pub(crate) fn next(
        &self,
        household: Id,
        rng: &mut impl CryptoRng,
    ) -> Option<(HouseholdKey, Vec<Older>)> {
        let next = HouseholdKey {
            number: self.present.number.checked_add(1)?,
            secret: Secret::random(rng),
        };
        let older = self
            .ends()
            .take(MOST_OLDER)
            .map(|key| key.seal_with(&next, household, rng))
            .collect();
        Some((next, older))
    }

    /// Older keys sealed with the present one, which does not lead to them: with these
    /// it does. None if it is not here.
    pub(crate) fn mend(&self, household: Id, rng: &mut impl CryptoRng) -> Vec<Older> {
        let Some(present) = self.present() else {
            return Vec::new();
        };
        self.ends()
            .filter(|key| key.number != present.number)
            .take(MOST_OLDER)
            .map(|key| key.seal_with(present, household, rng))
            .collect()
    }

    /// The keys to which no other one here leads, the newest first.
    fn ends(&self) -> impl Iterator<Item = &HouseholdKey> {
        let keys = self.keys.values().rev();
        keys.filter(|key| !self.led_to.contains(&key.number))
    }

    pub fn get(&self, number: u32) -> Option<&HouseholdKey> {
        self.keys.get(&number)
    }

    /// The newest one here. It is an earlier one than the list announces if someone
    /// kept the present one from this member.
    pub fn newest(&self) -> &HouseholdKey {
        let (_, newest) = self.keys.last_key_value().expect("there is always one");
        newest
    }

    /// The present key of the list, if it is here. Nothing is written with another.
    pub fn present(&self) -> Option<&HouseholdKey> {
        self.get(self.present.number)
    }

    /// What the list for which this ring was opened says of the present key.
    pub(crate) fn present_notice(&self) -> &KeyNotice {
        &self.present
    }

    /// The numbers of the announced keys that are not here. What was written
    /// with them does not open.
    pub fn missing(&self) -> Vec<u32> {
        let announced = 1..=self.present.number;
        let missing = announced.filter(|number| !self.keys.contains_key(number));
        missing.collect()
    }
}

/// What the list says of key `number`, out of `notices`, which begin with key 1.
fn notice_of(number: u32, notices: &[KeyNotice]) -> Option<&KeyNotice> {
    let place = usize::try_from(number.checked_sub(1)?).ok()?;
    notices.get(place)
}

#[cfg(test)]
impl HouseholdKey {
    pub(crate) fn copy(&self) -> Self {
        Self {
            number: self.number,
            secret: Secret::from_bytes(*self.secret.expose()),
        }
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
