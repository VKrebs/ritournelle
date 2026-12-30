//! What a device keeps for its member, and how it begins a household.
//!
//! What it keeps holds the member's secret, so it cannot be printed:
//!
//! ```compile_fail,E0277
//! # use ritournelle_core::device::Kept;
//! fn log(kept: &Kept) -> String {
//!     format!("{kept:?}")
//! }
//! ```

use std::collections::BTreeMap;

use rand_core::CryptoRng;
use serde::{Deserialize, Deserializer, Serialize, de};
use zeroize::Zeroizing;

use crate::Id;
use crate::crypto;
use crate::form;
use crate::household::{Change, Household, Present, Rejected};
use crate::keys::MemberSecret;
use crate::names::can_name_a_device;
use crate::record::{Profile, SealedRecord, Settings, Slot, Unread};
use crate::roster::Refused;
use crate::unlock::{self, Bundle, Means, Proof, RecoveryCode, UserName, Work, from_password};
use crate::wire::{Everything, NotOpened, Opened, SetUp, SignIn, Submitted};

/// The number that the bytes of `Kept` begin with. What changes takes the next one, so
/// that a later version can still read what a device has.
const FORMAT: u8 = 1;

const FINGERPRINT_PURPOSE: &str = "ritournelle/v1/seen-record";

/// What a device writes into its own storage, as long as its member is signed in there.
/// The secret is wiped from the memory when this is dropped.
pub struct Kept {
    /// Its place is the last entry that the device saw.
    pub bundle: Bundle,
    /// Nothing on a device that just signed in.
    pub seen: Seen,
}

/// How far a device has seen each record, by which it notices that the server gives back
/// an older one, or another in its place. What is missing stays remembered.
///
/// It is what the server gave, never what the device sent: if the answer to a change is
/// lost, another one may have come first. Only what sets up a household is seen from
/// the start, as nobody else can write there before.
///
/// The form is part of `Kept`: never change it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen(BTreeMap<Slot, Highest>);

/// The highest numbers of the versions of one record, and of the household keys that
/// sealed them, with the fingerprint of the sealed bytes of the last one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Highest {
    version: u32,
    key: u32,
    fingerprint: [u8; 32],
}

impl From<&SealedRecord> for Highest {
    fn from(record: &SealedRecord) -> Self {
        Self {
            version: record.version,
            key: record.key,
            fingerprint: crypto::fingerprint(FINGERPRINT_PURPOSE, &record.sealed),
        }
    }
}

impl Seen {
    /// Why this record cannot stand where the device saw what it saw.
    ///
    /// It is older also with a higher version, if it has an older key: an honest device
    /// writes with the present one, and whoever lost access knows those before. And it
    /// is another one also with a newer key, as each change has a version of its own.
    pub(crate) fn fault_of(&self, record: &SealedRecord) -> Option<Unread> {
        let seen = self.0.get(&record.slot)?;
        if record.version < seen.version || record.key < seen.key {
            return Some(Unread::Older);
        }
        let swapped = record.version == seen.version && Highest::from(record) != *seen;
        swapped.then_some(Unread::Swapped)
    }

    /// The highest version seen of this record, or 0.
    pub(crate) fn version_of(&self, slot: Slot) -> u32 {
        self.0.get(&slot).map_or(0, |seen| seen.version)
    }

    /// Remembers a record. Only for one that fits what is known, and that a member
    /// answers for who might write in it when they did: anyone could otherwise make up a
    /// number so high that the device would never take the right record again.
    ///
    /// With the server's help, such a member can still do just that, also one who is a
    /// former manager by now, as nobody can tell when they signed.
    pub(crate) fn note(&mut self, record: &SealedRecord) {
        self.0.insert(record.slot, record.into());
    }
}

impl Kept {
    /// The format number, what was seen, then the bundle, which has one length. Only for
    /// the storage of this device: whoever reads it can do all that the member can.
    pub fn to_bytes(&self) -> Zeroizing<Vec<u8>> {
        // Joined in one step, as a list that grows leaves copies of the secret behind.
        let seen = form::write(FORMAT, &self.seen);
        Zeroizing::new([&seen[..], &self.bundle.to_bytes()].concat())
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Refused> {
        // First, as a later version may have another length.
        form::without_number(FORMAT, bytes)?;
        let parts = bytes.split_last_chunk::<{ unlock::CONTENT }>();
        let (seen, bundle) = parts.ok_or(Refused::Broken)?;
        Ok(Self {
            seen: form::read(FORMAT, seen)?,
            bundle: Bundle::from_slice(bundle).map_err(|_| Refused::Broken)?,
        })
    }

    /// Opens what the server gives, and says what to keep from now on: the caller stores
    /// it in the place of what was there.
    ///
    /// If it is refused, what was kept comes back as it was. So neither a dishonest
    /// server nor one that was restored makes a device forget its keys.
    #[expect(
        clippy::result_large_err,
        reason = "the keys go back to the caller, and moving them once costs nothing here"
    )]
    pub fn open(self, everything: &Everything) -> Result<(Opened, Self), (NotOpened, Self)> {
        let Bundle {
            member,
            secret,
            anchor,
            since,
            ..
        } = &self.bundle;
        let mut seen = self.seen.clone();
        // The place stands for the whole list that the device knew.
        match everything.open_after(*member, secret, anchor, since, None, &mut seen) {
            Ok(opened) => {
                let since = opened.roster.place();
                let bundle = Bundle {
                    since,
                    ..self.bundle
                };
                Ok((opened, Self { bundle, seen }))
            }
            Err(why) => Err((why, self)),
        }
    }
}

/// What the server calls a device in the list of those where someone is signed in: its
/// browser and system, such as "Firefox, Android".
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DeviceName(String);

/// A text that cannot stand in a list of devices.
#[derive(Debug, PartialEq, Eq)]
pub struct NotADeviceName;

impl DeviceName {
    pub fn parse(text: &str) -> Result<Self, NotADeviceName> {
        let sound = can_name_a_device(text);
        sound.then(|| Self(text.to_owned())).ok_or(NotADeviceName)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for DeviceName {
    /// Only what `parse` takes, so that a message with another is not read.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = <&str>::deserialize(deserializer)?;
        Self::parse(text).map_err(|_| de::Error::custom("not the name of a device"))
    }
}

/// A household that was made on a device, and that no server knows yet. If it is
/// dropped, nothing of it was ever there.
pub struct SetUpDraft {
    user_name: UserName,
    work: Work,
    proof: Proof,
    password_lock: Vec<u8>,
    recovery_lock: Vec<u8>,
    founding: Submitted,
    settings: SealedRecord,
    profile: SealedRecord,
    kept: Kept,
}

/// Why a household is not made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotSetUp {
    /// Something in the settings cannot be used.
    Settings(Rejected),
    /// The name of the manager cannot be used.
    Profile(Rejected),
    /// This device has too little memory for the work of a password.
    TooLittleMemory,
    /// The list of members cannot begin like this. It does not happen with real
    /// randomness.
    List(Refused),
}

/// Makes a household, its first manager with a new secret, and the recovery code to show
/// them. It takes as long as a password does.
///
/// `password` is as `from_password` wants it. Whether it is long and rare enough, the
/// page has checked.
pub fn set_up(
    settings: Settings,
    profile: Profile,
    user_name: UserName,
    password: &str,
    rng: &mut impl CryptoRng,
) -> Result<(SetUpDraft, RecoveryCode), NotSetUp> {
    let (household, member) = (Id::random(rng), Id::random(rng));
    let secret = MemberSecret::random(rng);
    let founded = Submitted::found(household, member, &secret, rng);
    let (roster, keys, founding) = founded.map_err(NotSetUp::List)?;

    let write = |change, rng: &mut _| {
        // A household that is new has no record yet.
        let (none, seen) = (Present::None, Seen::default());
        Household::write(&roster, &keys, none, member, &secret, &seen, change, rng)
    };
    let settings = write(Change::Settings(settings), rng).map_err(NotSetUp::Settings)?;
    let named = Change::Profile {
        of: member,
        profile,
    };
    let profile = write(named, rng).map_err(NotSetUp::Profile)?;

    // Last, as it is slow.
    let work = Work::new(rng);
    let (proof, by_password) = from_password(&user_name, password, &work)
        // The work is what every device takes, so nothing else can be wrong with it.
        .map_err(|_| NotSetUp::TooLittleMemory)?;
    let code = RecoveryCode::random(rng);
    let bundle = Bundle {
        household,
        member,
        secret,
        anchor: roster.anchor(),
        since: roster.place(),
    };
    let mut seen = Seen::default();
    seen.note(&settings);
    seen.note(&profile);
    let draft = SetUpDraft {
        user_name,
        work,
        proof,
        password_lock: unlock::lock(&bundle, Means::Password, &by_password, rng),
        recovery_lock: unlock::lock(&bundle, Means::Recovery, &code.unlock_key(), rng),
        founding,
        settings,
        profile,
        kept: Kept { bundle, seen },
    };
    Ok((draft, code))
}

impl SetUpDraft {
    /// What to send, with the setup code as it was typed. The same code and device give
    /// the same bytes each time, so that it can be sent again if the answer was lost.
    pub fn message(&self, code: &str, device: &DeviceName) -> SetUp {
        SetUp {
            code: code.to_owned(),
            user_name: self.user_name.clone(),
            work: self.work,
            proof: self.proof.copy(),
            password_lock: self.password_lock.clone(),
            recovery_lock: self.recovery_lock.clone(),
            founding: self.founding.clone(),
            settings: self.settings.clone(),
            profile: self.profile.clone(),
            device: device.clone(),
        }
    }

    /// Signs in with the password that was just chosen, if the server says that it was set
    /// up already: it may have taken this very message, and lost its answer.
    pub fn sign_in(&self, device: &DeviceName) -> SignIn {
        SignIn {
            user_name: self.user_name.clone(),
            proof: self.proof.copy(),
            device: device.clone(),
        }
    }

    /// What the device keeps once the server has taken it.
    pub fn kept(&self) -> &Kept {
        &self.kept
    }

    /// The same, for whoever needs the rest no more.
    pub fn into_kept(self) -> Kept {
        self.kept
    }
}

#[cfg(test)]
mod tests;
