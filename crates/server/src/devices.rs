//! Members' devices for the tests of the server. They make with `core` what real
//! ones will send, and a changed app can make what no honest one does.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::{LazyLock, Mutex, PoisonError};

use getrandom::SysRng;
use getrandom::rand_core::UnwrapErr;
use ritournelle_core::crypto::fingerprint;
use ritournelle_core::device::{DeviceName, Seen, SetUpDraft, set_up};
use ritournelle_core::keys::{HouseholdKey, KeyRing, LinkSecret, MemberSecret, Older};
use ritournelle_core::record::{SealedRecord, Slot};
use ritournelle_core::roster::{Entry, Roster, SignedEntry};
use ritournelle_core::unlock::{Anchor, Place, Proof, UserName, Work};
use ritournelle_core::wire::{Everything, Mended, NotOpened, Opened, SignIn, Submitted};
use ritournelle_core::{Change, Household, Id, Present, Profile, Role, Settings, Wanted};
use rusqlite::Transaction;
use tempfile::TempDir;

use crate::sessions::Token;
use crate::storage::accounts::{self, AccountId};
use crate::storage::households::{Caller, Denied};
use crate::storage::{Storage, database_path, now};

// Household A: a manager, a member, a member without a login, an open invitation.
pub const A: u8 = 0xa0;
pub const ADA: u8 = 0xa1;
pub const SAM: u8 = 0xa2;
pub const KIM: u8 = 0xa3;
pub const OPEN: u8 = 0xa4;
// Household B, the same. It also has a member with a login, one without and an
// invitation whose identifiers are those of A, as the database allows: a change
// that forgets the household reaches both.
pub const B: u8 = 0xb0;
pub const BO: u8 = 0xb1;
pub const CLEO: u8 = 0xb2;
pub const DEE: u8 = 0xb3;
pub const THEIRS: u8 = 0xb4;
/// What no household has.
pub const UNKNOWN: u8 = 0xee;
/// What a test adds.
pub const NEW: u8 = 0xc1;
pub const LINK: u8 = 0xc2;

/// The links that Sam and his namesake came in with.
const USED: [u8; 3] = [0xd1, 0xd2, 0xd3];

pub fn id(n: u8) -> Id {
    Id::from_bytes([n; 16])
}

pub fn rng() -> UnwrapErr<SysRng> {
    UnwrapErr(SysRng)
}

// Keys take most of the time, so each is made once for all tests.
static MEMBERS: Kept<MemberSecret> = Kept::new();
static LINKS: Kept<LinkSecret> = Kept::new();

struct Kept<T: 'static>(LazyLock<Mutex<HashMap<(u8, u8), &'static T>>>);

impl<T> Kept<T> {
    const fn new() -> Self {
        Self(LazyLock::new(Mutex::default))
    }

    fn get(&self, of: (u8, u8), make: fn(&mut UnwrapErr<SysRng>) -> T) -> &'static T {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.entry(of)
            .or_insert_with(|| Box::leak(Box::new(make(&mut rng()))))
    }
}

/// The first keys of a member.
pub fn keys_of(household: u8, member: u8) -> &'static MemberSecret {
    MEMBERS.get((household, member), MemberSecret::random)
}

/// Other keys for a member.
pub fn new_keys_of(household: u8, member: u8) -> &'static MemberSecret {
    MEMBERS.get((household, !member), MemberSecret::random)
}

pub fn link_of(household: u8, invitation: u8) -> &'static LinkSecret {
    LINKS.get((household, invitation), LinkSecret::random)
}

/// The session that each member of these tests has from the start.
pub fn token_of(household: Id, member: Id) -> Token {
    let names = [&household.as_bytes()[..], member.as_bytes()].concat();
    Token::of_a_test(fingerprint("test/session", &names))
}

/// What a browser sends for a session.
pub fn cookie_of(token: &Token) -> String {
    let cookie = token.cookie();
    let (sent, _attributes) = cookie.to_str().unwrap().split_once(';').unwrap();
    sent.to_owned()
}

/// What the device of someone sends for their password. Working it out from one would
/// take each test a while.
pub fn proof_of(user_name: &str) -> Proof {
    postcard::from_bytes(&fingerprint("test/proof", user_name.as_bytes())).unwrap()
}

/// What stands for the keys of someone, locked by a `means`. It looks like a lock, and
/// nothing opens it.
pub fn lock_of(user_name: &str, means: &str) -> Vec<u8> {
    let bytes = fingerprint(means, user_name.as_bytes());
    let rest = bytes.into_iter().cycle().take(172);
    std::iter::once(1).chain(rest).collect()
}

/// The name of the device on which someone is signed in from the start.
pub fn device_of(user_name: &str) -> DeviceName {
    DeviceName::parse(&format!("Phone of {user_name}")).unwrap()
}

/// The work for everyone's password, but for the salt.
pub const WORK: Work = Work {
    memory_kib: 65536,
    passes: 3,
    salt: [5; 16],
};

/// What someone sends who knows the password of `knows`.
pub fn sign_in_as(user_name: &str, knows: &str) -> SignIn {
    SignIn {
        user_name: UserName::parse(user_name).unwrap(),
        proof: proof_of(knows),
        device: DeviceName::parse("Firefox, Linux").unwrap(),
    }
}

/// An account with a password and a session.
pub fn insert_login(
    transaction: &Transaction<'_>,
    household: Id,
    member: Id,
    user_name: &str,
    now: i64,
) -> AccountId {
    let login = accounts::Login {
        user_name: &UserName::parse(user_name).unwrap(),
        work: &WORK,
        proof: &proof_of(user_name),
        password_lock: &lock_of(user_name, "password"),
        recovery_lock: &lock_of(user_name, "recovery"),
    };
    let account = accounts::insert_account(transaction, &login, now).unwrap();
    let (token, device) = (token_of(household, member), device_of(user_name));
    accounts::insert_session(transaction, account, &token, &device, now).unwrap();
    account
}

/// The device of a member, with what it keeps for itself.
#[derive(Clone, Copy)]
pub struct Device {
    pub household: u8,
    pub member: u8,
    pub secret: &'static MemberSecret,
    pub anchor: Anchor,
    /// The last entry of the list when the device got its keys.
    pub since: Place,
}

/// What a device knows after it asked the server.
pub struct Look {
    pub device: Device,
    pub everything: Everything,
    pub opened: Opened,
    /// By the clock of the device.
    pub now: i64,
}

impl Device {
    /// A new household in this storage, with its first manager.
    pub fn founds(storage: &Storage, household: u8, member: u8, user_name: &str) -> Self {
        let secret = keys_of(household, member);
        let founded = Submitted::found(id(household), id(member), secret, &mut rng());
        let (roster, _, founding) = founded.unwrap();
        let stored = storage.add_test_login(&roster, &founding, user_name, now());
        stored.unwrap();
        Self {
            household,
            member,
            secret,
            anchor: roster.anchor(),
            since: roster.place(),
        }
    }

    pub fn caller(&self) -> Caller {
        Caller {
            household: id(self.household),
            member: id(self.member),
            session: self.token().fingerprint(),
            first_use_today: false,
        }
    }

    pub fn token(&self) -> Token {
        token_of(id(self.household), id(self.member))
    }

    pub fn open(&self, everything: &Everything) -> Result<Opened, NotOpened> {
        everything.open(
            id(self.member),
            self.secret,
            &self.anchor,
            &self.since,
            None,
        )
    }

    pub fn takes(&self, everything: Everything) -> Look {
        Look {
            device: *self,
            opened: self.open(&everything).unwrap(),
            everything,
            now: now(),
        }
    }

    pub fn looks(&self, storage: &Storage) -> Look {
        self.takes(storage.everything(&self.caller()).unwrap())
    }

    /// Sends what this makes of a fresh look. It must be accepted.
    pub fn does(&self, storage: &Storage, make: impl FnOnce(&Look) -> Submitted) {
        let submitted = make(&self.looks(storage));
        storage.change(&self.caller(), &submitted, now()).unwrap();
    }

    /// Mends what it can, if there is something. Tells whether there was.
    pub fn mends(&self, storage: &Storage) -> bool {
        let mended = self.looks(storage).opened.mend(&mut rng());
        if let Some(mended) = &mended {
            storage.mend(&self.caller(), mended).unwrap();
        }
        mended.is_some()
    }

    /// The same for a record.
    pub fn writes(&self, storage: &Storage, make: impl FnOnce(&Look) -> SealedRecord) {
        let record = make(&self.looks(storage));
        storage.write_record(&self.caller(), &record).unwrap();
    }

    /// Invites someone, new or `to`, who comes in with that link as `member`.
    pub fn lets_in(
        &self,
        storage: &Storage,
        [invitation, member]: [u8; 2],
        to: Option<u8>,
        user_name: &str,
    ) -> Self {
        self.does(storage, |look| look.invite(invitation, to));
        self.joins(storage, [invitation, member], user_name)
    }

    /// Someone comes in with a link of this household.
    pub fn joins(&self, storage: &Storage, names: [u8; 2], user_name: &str) -> Self {
        self.tries_to_join(storage, names, user_name, now())
            .unwrap()
    }

    /// The same at `now`, by the clocks of both. The new device gets the list
    /// from this one, and the household keys with the link alone.
    pub fn tries_to_join(
        &self,
        storage: &Storage,
        [invitation, member]: [u8; 2],
        user_name: &str,
        now: i64,
    ) -> Result<Self, Denied> {
        let look = self.looks(storage);
        let mut roster = look.opened.roster;
        let secret = keys_of(self.household, member);
        let link = link_of(self.household, invitation);
        let (home, notices) = (id(self.household), roster.notices());
        let locks = storage.test_locks(home).into_iter();
        let own = locks.filter_map(|(holder, number, locked)| {
            let expected = notices.iter().find(|notice| notice.number == number)?;
            let with = link.receiving();
            let open = |_| HouseholdKey::unlock(home, holder, with, &locked, expected).ok();
            Some(holder)
                .filter(|one| *one == id(invitation))
                .and_then(open)
        });
        let keys = KeyRing::open(home, own.collect(), &look.everything.older, notices).unwrap();
        let wanted = Wanted::Join {
            invitation: id(invitation),
            link,
        };
        let joining = Submitted::make(&roster, &keys, id(member), secret, &wanted, now, &mut rng());
        let joining = joining.unwrap();
        roster.accept(&joining.entry).unwrap();
        storage.add_test_login(&roster, &joining, user_name, now)?;
        Ok(Self {
            member,
            secret,
            since: roster.place(),
            ..*self
        })
    }
}

/// A change with nothing beside it.
pub fn alone(entry: SignedEntry) -> Submitted {
    Submitted {
        entry,
        older: Vec::new(),
        locks: Vec::new(),
        record: None,
        forget: false,
    }
}

impl Look {
    /// The whole change, as an honest app makes it.
    pub fn make(&self, wanted: &Wanted<'_>) -> Submitted {
        let Opened { roster, keys, .. } = &self.opened;
        let Device { member, secret, .. } = self.device;
        let (by, mut rng) = (id(member), rng());
        Submitted::make(roster, keys, by, secret, wanted, self.now, &mut rng).unwrap()
    }

    pub fn add(&self, member: u8, name: &str) -> Submitted {
        let profile = Profile { name: name.into() };
        self.make(&Wanted::Add {
            member: id(member),
            profile,
        })
    }

    pub fn invite(&self, invitation: u8, to: Option<u8>) -> Submitted {
        self.make(&Wanted::Invite {
            invitation: id(invitation),
            to: to.map(id),
            link: link_of(self.device.household, invitation),
        })
    }

    pub fn cancel(&self, invitation: u8) -> Submitted {
        let invitation = id(invitation);
        self.make(&Wanted::CancelInvitation { invitation })
    }

    pub fn role(&self, of: u8, to: Role) -> Submitted {
        self.make(&Wanted::ChangeRole { of: id(of), to })
    }

    pub fn remove(&self, of: u8) -> Submitted {
        let (of, forget) = (id(of), false);
        self.make(&Wanted::Remove { of, forget })
    }

    pub fn forget(&self, of: u8) -> Submitted {
        let (of, forget) = (id(of), true);
        self.make(&Wanted::Remove { of, forget })
    }

    /// Other keys for this member.
    pub fn renew(&self, new: &MemberSecret) -> Submitted {
        self.make(&Wanted::RenewKeys { new })
    }

    pub fn name(&self, of: u8, name: &str) -> SealedRecord {
        self.record(change_name(of, name))
    }

    pub fn away(&self, of: u8, away: bool) -> SealedRecord {
        self.record(Change::Away { of: id(of), away })
    }

    pub fn time_zone(&self, name: &str) -> SealedRecord {
        self.record(change_time_zone(name))
    }

    pub fn record(&self, change: Change) -> SealedRecord {
        self.record_in(&self.opened.roster, change)
    }

    /// The record as someone would write it for whom this list is right.
    pub fn record_in(&self, roster: &Roster, change: Change) -> SealedRecord {
        let slot = match &change {
            Change::Settings(_) => Slot::Household,
            Change::Away { of, .. } | Change::Profile { of, .. } => Slot::Member(*of),
        };
        let records = &self.everything.records;
        let present = records.iter().find(|record| record.slot == slot);
        let present = present.map_or(Present::None, Present::Keep);
        let Device { member, secret, .. } = self.device;
        let keys = &self.opened.keys;
        let mut rng = rng();
        let seen = Seen::default();
        Household::write(
            roster,
            keys,
            present,
            id(member),
            secret,
            &seen,
            change,
            &mut rng,
        )
        .unwrap()
    }

    pub fn name_of(&self, member: u8) -> Option<&str> {
        let profile = self.member(member).profile.as_ref()?;
        Some(&profile.name)
    }

    pub fn member(&self, member: u8) -> &ritournelle_core::Member {
        let mut members = self.opened.household.members.iter();
        members.find(|one| one.id == id(member)).unwrap()
    }
}

/// The settings of a household in this time zone. Only that differs in the tests.
pub fn change_time_zone(name: &str) -> Change {
    Change::Settings(Settings {
        name: "Rue des Lilas".to_owned(),
        time_zone: name.to_owned(),
        first_day: 1,
    })
}

pub fn time_zone_of(household: &Household) -> Option<&str> {
    let settings = household.settings.as_ref()?;
    Some(&settings.time_zone)
}

pub fn change_name(of: u8, name: &str) -> Change {
    let name = name.to_owned();
    Change::Profile {
        of: id(of),
        profile: Profile { name },
    }
}

/// An entry as a changed app could make it: signed rightly, and not checked.
pub fn forge(entry: &Entry, by: &MemberSecret) -> SignedEntry {
    let entry = postcard::to_extend(entry, vec![1]).unwrap();
    SignedEntry {
        signature: by.signing().sign("ritournelle/v1/roster-entry", &entry),
        second: None,
        entry,
    }
}

/// The same for other keys of `by`, which sign it too.
pub fn forge_renewal(entry: &Entry, by: &MemberSecret, new: &MemberSecret) -> SignedEntry {
    let mut signed = forge(entry, by);
    let purpose = "ritournelle/v1/roster-entry-second";
    signed.second = Some(new.signing().sign(purpose, &signed.entry));
    signed
}

/// A server's data, made once and copied for each test.
struct Made {
    database: Vec<u8>,
    ada: Device,
    sam: Device,
}

static ONLY_A: LazyLock<Made> = LazyLock::new(|| {
    let folder = tempfile::tempdir().unwrap();
    let storage = Storage::open(folder.path()).unwrap();
    let ada = Device::founds(&storage, A, ADA, "ada");
    let sam = ada.lets_in(&storage, [USED[0], SAM], None, "sam");
    ada.does(&storage, |look| look.add(KIM, "Kim"));
    ada.writes(&storage, |look| look.time_zone("Europe/Paris"));
    ada.writes(&storage, |look| look.name(ADA, "Ada"));
    sam.writes(&storage, |look| look.name(SAM, "Sam"));
    ada.does(&storage, |look| look.invite(OPEN, None));
    Made {
        database: closed(storage, &folder),
        ada,
        sam,
    }
});

static A_AND_B: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let (folder, storage) = copied(&ONLY_A.database);
    let bo = Device::founds(&storage, B, BO, "bo");
    bo.lets_in(&storage, [USED[1], CLEO], None, "cleo");
    bo.lets_in(&storage, [USED[2], SAM], None, "twin");
    // Someone who left, so that there is an older key.
    bo.does(&storage, |look| look.add(NEW, "Eli"));
    bo.does(&storage, |look| look.remove(NEW));
    bo.does(&storage, |look| look.add(DEE, "Dee"));
    bo.does(&storage, |look| look.add(KIM, "Kit"));
    bo.writes(&storage, |look| look.time_zone("Asia/Tokyo"));
    bo.writes(&storage, |look| look.away(SAM, true));
    bo.does(&storage, |look| look.invite(THEIRS, None));
    bo.does(&storage, |look| look.invite(OPEN, Some(KIM)));
    closed(storage, &folder)
});

/// The one file that a closed database is in.
fn closed(storage: Storage, folder: &TempDir) -> Vec<u8> {
    drop(storage);
    fs::read(database_path(folder.path())).unwrap()
}

fn copied(database: &[u8]) -> (TempDir, Storage) {
    let folder = tempfile::tempdir().unwrap();
    fs::write(database_path(folder.path()), database).unwrap();
    let storage = Storage::open(folder.path()).unwrap();
    (folder, storage)
}

pub const PASSWORD: &str = "four unrelated words here";
pub const SETUP_CODE: &str = "ABCD-EFGH-JKMN-PQRS";

/// A household that a device made for a new server, with the real work of its password,
/// which takes a moment. Its manager is called `ada` there.
pub static DRAFT: LazyLock<SetUpDraft> = LazyLock::new(|| draft("ada"));

/// The same for another manager, made anew each time.
pub fn draft(user_name: &str) -> SetUpDraft {
    let Change::Settings(settings) = change_time_zone("Europe/Paris") else {
        unreachable!()
    };
    let profile = Profile { name: "Ada".into() };
    let user_name = UserName::parse(user_name).unwrap();
    let made = set_up(settings, profile, user_name, PASSWORD, &mut rng());
    made.unwrap().0
}

/// A server that nobody has set up.
pub fn empty() -> (TempDir, Storage) {
    let folder = tempfile::tempdir().unwrap();
    let storage = Storage::open(folder.path()).unwrap();
    (folder, storage)
}

/// A server with household A alone, and one with B beside it.
pub fn only_a() -> (TempDir, Storage) {
    copied(&ONLY_A.database)
}

pub fn a_and_b() -> (TempDir, Storage) {
    copied(&A_AND_B)
}

pub fn ada() -> Device {
    ONLY_A.ada
}

pub fn sam() -> Device {
    ONLY_A.sam
}

/// An older key as Ada could send it to household A. It names nobody.
pub fn mended() -> Mended {
    Mended {
        older: vec![Older {
            number: 1,
            sealed_with: 2,
            sealed: vec![0; 73],
        }],
    }
}

/// The files of the folder that hold one of these texts or bytes.
///
/// Windows refuses to read a file of which a part is locked, as in two files
/// of a running server. Neither can hold any: the lock file is empty, and
/// `-shm` is an index of page numbers.
pub fn files_with(folder: &Path, wanted: &[&[u8]]) -> Vec<String> {
    let locked = |name: &str| cfg!(windows) && (name.ends_with(".lock") || name.ends_with("-shm"));
    fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap())
        .filter(|entry| !locked(entry.file_name().to_str().unwrap()))
        .filter(|entry| {
            let content = fs::read(entry.path()).unwrap();
            wanted.iter().any(|wanted| {
                // The database splits long content over its pages.
                has(&content, &wanted[..wanted.len().min(32)])
            })
        })
        .map(|entry| entry.file_name().into_string().unwrap())
        .collect()
}

/// Whether the content has these bytes somewhere.
pub fn has(content: &[u8], wanted: &[u8]) -> bool {
    content.windows(wanted.len()).any(|part| part == wanted)
}
