//! What a web page asks of these rules, step by step: setting up a household, signing in
//! with a password, and opening what the server gives.
//!
//! It takes and gives messages as bytes, plain texts, and short codes for what goes wrong.
//! `wasm` hands it to the browser, where the keeper (`web/src/keeper`) calls it.

use rand_core::CryptoRng;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::crypto::Unreadable;
use crate::device::{DeviceName, Kept, NotADeviceName, NotSetUp, Seen, SetUpDraft, set_up};
use crate::form::{self, NotRead};
use crate::household::{Household, Rejected};
use crate::record::{Profile, Settings, Slot, Unread};
use crate::roster::Refused;
use crate::unlock::{
    self, Means, NotAUserName, Place, Proof, RecoveryCode, UnlockKey, UserName, WeakWork, Work,
    from_password,
};
use crate::wire::{
    AskWork, CheckCode, Everything, Message, NotOpened, Opened, PasswordLock, SignIn, SignedIn,
};
use crate::{Id, Role};

/// Why a step is not done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// This cannot be a user name.
    UserName,
    /// This cannot be the name of a household.
    HouseholdName,
    /// This cannot be the name of a member.
    MemberName,
    /// This is no time zone, or no day of the week.
    Settings,
    /// This device has too little memory for a password, or the server asks for more than
    /// any lock does.
    TooLittleMemory,
    /// The server took the password, but the lock that it gave does not open with it: it is
    /// damaged, or another one.
    Lock,
    /// The server gives the list of another household than the one that this device knows.
    OtherHousehold,
    /// The server gives a list that does not go on from the one that this device knows: a
    /// backup was restored, or the server is dishonest. The two look the same.
    OutOfStep(Offer),
    /// Someone signs in to another household than the one that this device was in before.
    /// Of the founding, which stands for it.
    NewHousehold([u8; 32]),
    /// A newer version made it.
    TooNew,
    /// What the server gave, or what the device kept, is not right.
    Damaged,
    /// Nothing that a person or a server did: the page made a mistake.
    Failed,
}

/// The list that the server gives in the place of the known one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offer {
    /// Its last entry.
    pub place: Place,
    /// How many of the known changes it lacks at least.
    pub missing: u32,
}

impl Offer {
    fn new(place: Place, known: &Place) -> Self {
        // One that is as long lacks the last one, or it would be the same.
        let missing = known.number.saturating_sub(place.number).max(1);
        Self { place, missing }
    }
}

impl Fault {
    /// What the page knows it by: `Failure` in `web/src/keeper/messages.ts` has each.
    pub fn code(self) -> &'static str {
        match self {
            Self::UserName => "bad_user_name",
            Self::HouseholdName => "bad_household_name",
            Self::MemberName => "bad_name",
            Self::Settings => "bad_settings",
            Self::TooLittleMemory => "too_little_memory",
            Self::Lock => "lock",
            Self::OtherHousehold => "other_household",
            Self::OutOfStep(_) => "out_of_step",
            Self::NewHousehold(_) => "new_household",
            Self::TooNew => "too_new",
            Self::Damaged => "damaged",
            Self::Failed => "failed",
        }
    }

    /// What a person can say yes to, for `open_new`: this list or this household, and no
    /// other.
    pub fn offered(self) -> Option<Vec<u8>> {
        match self {
            Self::OutOfStep(Offer { place, .. }) => {
                Some([&[1][..], &place.number.to_be_bytes(), &place.fingerprint].concat())
            }
            Self::NewHousehold(founding) => Some([&[2][..], &founding].concat()),
            _ => None,
        }
    }

    /// How many changes a list lacks at least.
    pub fn missing(self) -> u32 {
        match self {
            Self::OutOfStep(offer) => offer.missing,
            _ => 0,
        }
    }
}

impl From<NotAUserName> for Fault {
    fn from(_: NotAUserName) -> Self {
        Self::UserName
    }
}

impl From<NotADeviceName> for Fault {
    fn from(_: NotADeviceName) -> Self {
        Self::Failed
    }
}

impl From<Unreadable> for Fault {
    fn from(_: Unreadable) -> Self {
        Self::Lock
    }
}

impl From<WeakWork> for Fault {
    fn from(why: WeakWork) -> Self {
        match why {
            WeakWork::TooLittle => Self::Damaged,
            WeakWork::TooMuch => Self::TooLittleMemory,
        }
    }
}

impl From<Refused> for Fault {
    fn from(why: Refused) -> Self {
        match why {
            Refused::TooNew => Self::TooNew,
            _ => Self::Damaged,
        }
    }
}

impl From<NotOpened> for Fault {
    fn from(why: NotOpened) -> Self {
        match why {
            NotOpened::List(why) => why.into(),
            // `checked` tells more of it.
            NotOpened::OtherList => Self::Damaged,
            // An honest server ends the session of who is no member any more. And no page
            // renews the keys of a member yet: one that does needs a code for these.
            NotOpened::NotAMember | NotOpened::OtherKeys | NotOpened::NoKey => Self::Damaged,
        }
    }
}

impl From<NotSetUp> for Fault {
    fn from(why: NotSetUp) -> Self {
        match why {
            NotSetUp::Settings(Rejected::BadName) => Self::HouseholdName,
            NotSetUp::Settings(Rejected::BadTimeZone | Rejected::BadFirstDay) => Self::Settings,
            NotSetUp::Profile(Rejected::BadName) => Self::MemberName,
            NotSetUp::TooLittleMemory => Self::TooLittleMemory,
            NotSetUp::Settings(_) | NotSetUp::Profile(_) | NotSetUp::List(_) => Self::Failed,
        }
    }
}

/// Asks whether this is the setup code.
pub fn check_code(code: &str) -> Vec<u8> {
    let code = code.to_owned();
    CheckCode { code }.to_bytes()
}

/// Asks how much work the password of this user takes.
pub fn ask_work(user_name: &str) -> Result<Vec<u8>, Fault> {
    let user_name = UserName::parse(user_name)?;
    Ok(AskWork { user_name }.to_bytes())
}

/// A household that no server knows yet, with the recovery code of its manager.
pub struct Founding {
    draft: SetUpDraft,
    code: RecoveryCode,
}

impl Founding {
    /// The user name and the password are in the form that `UserName` and `from_password`
    /// want.
    pub fn new(
        settings: Settings,
        name: &str,
        user_name: &str,
        password: &str,
        rng: &mut impl CryptoRng,
    ) -> Result<Self, Fault> {
        let user_name = UserName::parse(user_name)?;
        let name = name.to_owned();
        let (draft, code) = set_up(settings, Profile { name }, user_name, password, rng)?;
        Ok(Self { draft, code })
    }

    /// To show it once.
    pub fn recovery_code(&self) -> Zeroizing<String> {
        Zeroizing::new(self.code.to_string())
    }

    /// Sets up the server. The same each time for the same setup code and device.
    pub fn message(&self, code: &str, device: &str) -> Result<Vec<u8>, Fault> {
        let device = DeviceName::parse(device)?;
        Ok(self.draft.message(code, &device).to_bytes())
    }

    /// Signs in to a server that says that it is set up already: see `SetUpDraft::sign_in`.
    pub fn sign_in(&self, device: &str) -> Result<Vec<u8>, Fault> {
        let device = DeviceName::parse(device)?;
        Ok(self.draft.sign_in(&device).to_bytes())
    }

    /// What the device keeps once the server has taken it.
    pub fn kept(&self) -> Zeroizing<Vec<u8>> {
        self.draft.kept().to_bytes()
    }
}

/// Someone who typed their password on a device that does not have their keys.
pub struct Attempt {
    user_name: UserName,
    proof: Proof,
    key: UnlockKey,
}

impl Attempt {
    /// As slow as a password is. `work` is what the server answered to `ask_work`, and the
    /// user name what the person typed, never what a server says.
    pub fn new(user_name: &str, password: &str, work: &[u8]) -> Result<Self, Fault> {
        let user_name = UserName::parse(user_name)?;
        let (proof, key) = from_password(&user_name, password, &Work::from_bytes(work)?)?;
        Ok(Self {
            user_name,
            proof,
            key,
        })
    }

    /// Signs in.
    pub fn message(&self, device: &str) -> Result<Vec<u8>, Fault> {
        let sign_in = SignIn {
            user_name: self.user_name.clone(),
            proof: self.proof.copy(),
            device: DeviceName::parse(device)?,
        };
        Ok(sign_in.to_bytes())
    }

    /// What a device keeps that has just got the member's keys. Only once `open` took what
    /// the server gives with them is it worth keeping.
    pub fn unlock(&self, signed_in: &[u8]) -> Result<Zeroizing<Vec<u8>>, Fault> {
        let given = SignedIn::from_bytes(signed_in)?;
        let (household, member, lock) = (given.household, given.member, &given.lock);
        let bundle = unlock::unlock(household, member, Means::Password, &self.key, lock)?;
        let seen = Seen::default();
        Ok(Kept { bundle, seen }.to_bytes())
    }

    /// The member's keys locked again, if the list has gone on between what `unlock` gave
    /// and what is `kept` now: a later new device then takes no list from before that.
    pub fn lock_again(
        &self,
        unlocked: &[u8],
        kept: &[u8],
        rng: &mut impl CryptoRng,
    ) -> Result<Option<Vec<u8>>, Fault> {
        let before = Kept::from_bytes(unlocked)?.bundle.since;
        let bundle = Kept::from_bytes(kept)?.bundle;
        if bundle.since == before {
            return Ok(None);
        }
        let lock = unlock::lock(&bundle, Means::Password, &self.key, rng);
        Ok(Some(PasswordLock { lock }.to_bytes()))
    }
}

/// Opens what the server gives for what the device kept. Gives what the page shows, and
/// what the device keeps from now on. If it fails, what was kept stays as it is.
pub fn open(kept: &[u8], everything: &[u8]) -> Result<(Shown, Zeroizing<Vec<u8>>), Fault> {
    let (opened, kept) = checked(kept, everything)?;
    Ok((Shown::new(opened, kept.bundle.member), kept.to_bytes()))
}

/// The same for a device that just got the keys (`Attempt::unlock`). It may have been in
/// a household before, and then it has what it `knew` when its keys went. A list that lacks
/// this, or another household, is refused until a person decided about it. What they
/// `accepted` is `Fault::offered` of that refusal: if the server gives something else after
/// the yes, it is refused again.
///
/// Nobody is asked about a list that lacks what the keys themselves came with. The server
/// has both from one moment, so no backup explains it.
pub fn open_new(
    unlocked: &[u8],
    everything: &[u8],
    knew: Option<&[u8]>,
    accepted: &[u8],
) -> Result<(Shown, Zeroizing<Vec<u8>>), Fault> {
    let knew = match knew.map(|bytes| form::read::<Known>(KNOWN_FORMAT, bytes)) {
        // What is spoilt is worth nothing, and must not keep anyone out.
        None | Some(Err(NotRead::Broken)) => None,
        Some(Err(NotRead::TooNew)) => return Err(Fault::TooNew),
        Some(Ok(knew)) => Some(knew),
    };
    let (opened, kept) = checked(unlocked, everything).map_err(|why| match why {
        Fault::OutOfStep(_) => Fault::Damaged,
        other => other,
    })?;
    let question = knew.and_then(|knew| {
        let anchor = kept.bundle.anchor.0;
        if knew.anchor != anchor {
            return Some(Fault::NewHousehold(anchor));
        }
        let offer = Offer::new(opened.roster.place(), &knew.since);
        (!opened.roster.holds(&knew.since)).then_some(Fault::OutOfStep(offer))
    });
    match question {
        Some(asks) if asks.offered().as_deref() != Some(accepted) => Err(asks),
        _ => Ok((Shown::new(opened, kept.bundle.member), kept.to_bytes())),
    }
}

fn checked(kept: &[u8], everything: &[u8]) -> Result<(Opened, Kept), Fault> {
    let kept = Kept::from_bytes(kept)?;
    let everything = Everything::from_bytes(everything)?;
    // Told apart from a list that is damaged further on.
    let begins = everything.entries.first().map(|entry| entry.fingerprint());
    if begins.is_some_and(|founding| founding != kept.bundle.anchor.0) {
        return Err(Fault::OtherHousehold);
    }
    let last = everything.entries.last().map(|entry| Place {
        number: everything.entries.len().try_into().unwrap_or(u32::MAX),
        fingerprint: entry.fingerprint(),
    });
    kept.open(&everything).map_err(|(why, kept)| match last {
        Some(last) if why == NotOpened::OtherList => {
            Fault::OutOfStep(Offer::new(last, &kept.bundle.since))
        }
        _ => why.into(),
    })
}

/// What stays on a device whose keys are gone: which household it was in, and how far the
/// list went. Two fingerprints and a number, which open and tell nothing.
///
/// The form is kept on devices: never change it, but give it the next number.
#[derive(Serialize, Deserialize)]
struct Known {
    anchor: [u8; 32],
    since: Place,
}

const KNOWN_FORMAT: u8 = 1;

/// What of `kept` outlives it, for `open_new`.
pub fn known(kept: &[u8]) -> Result<Vec<u8>, Fault> {
    let bundle = Kept::from_bytes(kept)?.bundle;
    let known = Known {
        anchor: bundle.anchor.0,
        since: bundle.since,
    };
    Ok(form::write(KNOWN_FORMAT, &known))
}

/// A household as a page shows it: no keys, and nothing that names one.
#[derive(Debug)]
pub struct Shown {
    /// `None` if they cannot be read. `unread` says why.
    pub settings: Option<Settings>,
    /// Which of the members this is.
    pub me: String,
    /// Those who belong to it now.
    pub members: Vec<MemberShown>,
    pub unread: Vec<UnreadShown>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemberShown {
    pub id: String,
    /// `None` if it cannot be read.
    pub name: Option<String>,
    pub manager: bool,
}

/// Something that is not shown, or not all of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnreadShown {
    /// The member whose record it is, also a former one, or `None` for the household's.
    pub of: Option<String>,
    /// `UnreadReason` in `web/src/keeper/messages.ts` has each.
    pub why: &'static str,
    /// Who signed for another list of members.
    pub by: Option<String>,
}

impl Shown {
    fn new(opened: Opened, me: Id) -> Self {
        let Household {
            settings,
            members,
            ignored,
        } = opened.household;
        let present = members.into_iter().filter(|member| member.present);
        let members = present.map(|member| MemberShown {
            id: member.id.to_string(),
            name: member.profile.map(|profile| profile.name),
            manager: member.role == Role::Manager,
        });
        let unread = ignored.into_iter();
        Self {
            settings,
            me: me.to_string(),
            members: members.collect(),
            unread: unread
                .map(|(slot, why)| UnreadShown::new(slot, why))
                .collect(),
        }
    }
}

impl UnreadShown {
    fn new(slot: Slot, why: Unread) -> Self {
        let code = match why {
            Unread::Older => "older",
            Unread::Swapped => "swapped",
            Unread::OtherList(_) => "other_list",
            Unread::MissingKey => "missing_key",
            Unread::OlderList => "older_list",
            Unread::TooNew => "too_new",
            Unread::Broken => "broken",
            Unread::Missing => "missing",
        };
        let of = match slot {
            Slot::Household => None,
            Slot::Member(id) => Some(id.to_string()),
        };
        let by = match why {
            Unread::OtherList(by) => by.map(|id| id.to_string()),
            _ => None,
        };
        Self { of, why: code, by }
    }
}

#[cfg(test)]
mod tests;
