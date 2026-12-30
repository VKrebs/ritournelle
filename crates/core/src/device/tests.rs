//! The tests of `device`, against a server that gives what it wants.

use std::sync::LazyLock;

use rand_core::Rng;

use super::*;
use crate::crypto::sealed_length;
use crate::crypto::test_random::NotRandom;
use crate::household::Change;
use crate::keys::Older;
use crate::record::{STEP, Unread};
use crate::unlock::{UnlockKey, unlock};
use crate::wire::Message;
use crate::{Role, Wanted};

const PASSWORD: &str = "correct horse battery staple";
const NOW: i64 = 1_800_000_000;
/// Kim, who is added by name and removed again, to bring a new household key.
fn kim() -> Id {
    Id::from_bytes([3; 16])
}

/// What setting up gives, as bytes: each test reads copies of its own.
struct Made {
    message: Vec<u8>,
    kept: Zeroizing<Vec<u8>>,
    code: String,
}

// The password takes its real work, which is long, so each is made once.
static HOME: LazyLock<Made> = LazyLock::new(|| make(&mut NotRandom::default()));
static OTHER_HOME: LazyLock<Made> = LazyLock::new(|| make(&mut other_random()));

fn make(rng: &mut NotRandom) -> Made {
    let made = set_up(settings("Home"), profile("Alex"), sam(), PASSWORD, rng);
    let (draft, code) = made.map_err(|why| format!("{why:?}")).unwrap();
    Made {
        message: draft.message("ABCD", &phone()).to_bytes(),
        kept: draft.into_kept().to_bytes(),
        code: code.to_string(),
    }
}

/// Bytes that `NotRandom` gives after all that setting up needs, so that no key is
/// made twice.
fn other_random() -> NotRandom {
    let mut rng = NotRandom::default();
    rng.fill_bytes(&mut [0; 32 * 100]);
    rng
}

fn settings(name: &str) -> Settings {
    Settings {
        name: name.to_owned(),
        time_zone: "Europe/Paris".to_owned(),
        first_day: 1,
    }
}

fn profile(name: &str) -> Profile {
    let name = name.to_owned();
    Profile { name }
}

fn sam() -> UserName {
    UserName::parse("sam").unwrap()
}

fn phone() -> DeviceName {
    DeviceName::parse("Firefox, Android").unwrap()
}

fn message_of(made: &Made) -> SetUp {
    SetUp::from_bytes(&made.message).unwrap()
}

fn kept() -> Kept {
    Kept::from_bytes(&HOME.kept).ok().unwrap()
}

/// What a server has of the household, and what its manager's device writes.
struct Server {
    everything: Everything,
    rng: NotRandom,
}

impl Server {
    fn new() -> Self {
        Self::with(message_of(&HOME))
    }

    fn with(set_up: SetUp) -> Self {
        let mut server = Self {
            everything: Everything {
                entries: Vec::new(),
                locks: Vec::new(),
                older: Vec::new(),
                records: vec![set_up.settings, set_up.profile],
            },
            rng: other_random(),
        };
        server.takes(set_up.founding);
        server
    }

    fn takes(&mut self, submitted: Submitted) {
        let given = &mut self.everything;
        if let Some(key) = submitted.entry.read().unwrap().key {
            // The manager is the only one with a login.
            given.locks.push((key.number, submitted.locks[0].1.clone()));
        }
        given.entries.push(submitted.entry);
        given.older.extend(submitted.older);
        given.records.extend(submitted.record);
    }

    fn does(&mut self, wanted: &Wanted<'_>) {
        let (opened, Kept { bundle, .. }) = opens(kept(), &self.everything);
        let (roster, keys) = (&opened.roster, &opened.keys);
        let (by, secret) = (bundle.member, &bundle.secret);
        let made = Submitted::make(roster, keys, by, secret, wanted, NOW, &mut self.rng);
        self.takes(made.unwrap());
    }

    fn adds_kim(&mut self) {
        self.does(&Wanted::Add {
            member: kim(),
            profile: profile("Kim"),
        });
    }

    fn brings_a_new_key(&mut self) {
        self.adds_kim();
        let (of, forget) = (kim(), true);
        self.does(&Wanted::Remove { of, forget });
        self.everything.records.pop();
    }

    /// Puts this record in the place of the present one of the household.
    fn puts(&mut self, record: SealedRecord) -> SealedRecord {
        assert_eq!(record.slot, Slot::Household);
        std::mem::replace(&mut self.everything.records[0], record)
    }

    /// The next settings, as someone writes them who opened this. Gives the old ones.
    fn renames(&mut self, by: &Opened, name: &str) -> SealedRecord {
        let bundle = kept().bundle;
        let written = Household::write(
            &by.roster,
            &by.keys,
            Present::Keep(&self.everything.records[0]),
            bundle.member,
            &bundle.secret,
            &Seen::default(),
            Change::Settings(settings(name)),
            &mut self.rng,
        );
        self.puts(written.unwrap())
    }

    /// What this device makes of a change, by what it keeps.
    fn writes(
        &mut self,
        (opened, kept): (&Opened, &Kept),
        present: Present<'_>,
        change: Change,
    ) -> Result<SealedRecord, Rejected> {
        let Kept { bundle, seen } = kept;
        Household::write(
            &opened.roster,
            &opened.keys,
            present,
            bundle.member,
            &bundle.secret,
            seen,
            change,
            &mut self.rng,
        )
    }
}

fn opens(kept: Kept, everything: &Everything) -> (Opened, Kept) {
    let opened = kept.open(everything);
    opened.map_err(|(why, _)| format!("{why:?}")).unwrap()
}

fn name_of(opened: &Opened) -> Option<&str> {
    let settings = opened.household.settings.as_ref()?;
    Some(&settings.name)
}

/// What is wrong with the record of the household. Nothing may be with the others.
fn fault_of(opened: &Opened) -> Option<Unread> {
    match opened.household.ignored[..] {
        [] => None,
        [(Slot::Household, why)] => Some(why),
        ref more => panic!("{more:?}"),
    }
}

/// The device stores what it keeps, and reads it at its next start.
fn restarted(kept: &Kept) -> Kept {
    Kept::from_bytes(&kept.to_bytes()).ok().unwrap()
}

#[test]
fn a_device_keeps_what_it_has_seen() {
    let mut server = Server::new();
    let (first, kept) = opens(kept(), &server.everything);
    assert_eq!(name_of(&first), Some("Home"));
    assert_eq!(kept.bundle.since, first.roster.place());
    // What the device made itself, it has seen before it asks the server.
    assert_eq!(kept.seen, self::kept().seen);
    assert_ne!(kept.seen, Seen::default());

    server.brings_a_new_key();
    let (opened, kept) = opens(restarted(&kept), &server.everything);
    let old = server.renames(&opened, "The Attic");
    let (opened, kept) = opens(restarted(&kept), &server.everything);

    assert_eq!(name_of(&opened), Some("The Attic"));
    assert_eq!(opened.household.ignored, []);
    // The list and the record that it saw last.
    assert_eq!(kept.bundle.since.number, 3);
    assert_eq!(kept.bundle.since, opened.roster.place());
    let new = server.puts(old);
    assert_eq!((new.version, new.key), (2, 2));
    let (opened, _) = opens(restarted(&kept), &server.everything);
    assert_eq!(fault_of(&opened), Some(Unread::Older));
}

#[test]
fn a_record_older_than_the_one_seen_is_left_out() {
    let mut server = Server::new();
    let (opened, kept) = opens(kept(), &server.everything);
    let old = server.renames(&opened, "The Attic");
    let (_, mut kept) = opens(kept, &server.everything);
    let new = server.puts(old);

    // However often the server tries.
    for _ in 0..2 {
        let opened;
        (opened, kept) = opens(kept, &server.everything);
        assert_eq!(name_of(&opened), None);
        assert_eq!(fault_of(&opened), Some(Unread::Older));
        // The others are shown.
        let alex = opened.household.members[0].profile.as_ref();
        assert_eq!(alex.unwrap().name, "Alex");
    }

    server.puts(new);
    let (opened, _) = opens(kept, &server.everything);
    assert_eq!(name_of(&opened), Some("The Attic"));
}

#[test]
fn a_higher_version_under_an_older_key_is_left_out() {
    let mut server = Server::new();
    let (before, _) = opens(kept(), &server.everything);
    let first = server.everything.records[0].clone();
    server.brings_a_new_key();
    let (after, kept) = opens(kept(), &server.everything);
    server.renames(&after, "The Attic");
    let (_, kept) = opens(kept, &server.everything);

    // Someone who lost access knows the key from before.
    server.puts(first);
    server.renames(&before, "Mine");
    server.renames(&before, "All mine");

    let false_one = &server.everything.records[0];
    assert_eq!((false_one.version, false_one.key), (3, 1));
    let (opened, _) = opens(kept, &server.everything);
    assert_eq!(name_of(&opened), None);
    assert_eq!(fault_of(&opened), Some(Unread::Older));
    // Only what the device remembers tells it.
    let new_device = Kept {
        seen: Seen::default(),
        ..self::kept()
    };
    let (opened, _) = opens(new_device, &server.everything);
    assert_eq!(name_of(&opened), Some("All mine"));
}

#[test]
fn a_record_swapped_for_another_of_the_same_version_is_left_out() {
    let mut server = Server::new();
    let (before, kept) = opens(kept(), &server.everything);
    let first = server.renames(&before, "The Attic");
    let (_, mut kept) = opens(kept, &server.everything);
    let attic = server.puts(first.clone());
    server.renames(&before, "The Cellar");
    let cellar = server.everything.records[0].clone();
    // The same version under the next key, which only looks newer.
    server.brings_a_new_key();
    let (after, _) = opens(self::kept(), &server.everything);
    let fresh = Kept {
        seen: Seen::default(),
        ..self::kept()
    };
    let change = Change::Settings(settings("The Garden"));
    let garden = server.writes((&after, &fresh), Present::Keep(&first), change);

    for (other, key) in [(cellar, 1), (garden.unwrap(), 2)] {
        assert_eq!((other.version, other.key), (2, key));
        server.puts(other);
        let opened;
        (opened, kept) = opens(kept, &server.everything);
        assert_eq!(name_of(&opened), None);
        assert_eq!(fault_of(&opened), Some(Unread::Swapped));
    }

    server.puts(attic);
    let (opened, _) = opens(kept, &server.everything);
    assert_eq!(name_of(&opened), Some("The Attic"));
}

/// A device remembers what the server gave, and not what it sent. So it may learn
/// later that another change came first.
#[test]
fn a_device_that_got_no_answer_takes_what_the_server_has() {
    let mut server = Server::new();
    let (opened, kept) = opens(kept(), &server.everything);
    let present = server.everything.records[0].clone();
    let change = Change::Settings(settings("Mine"));
    let sent = server.writes((&opened, &kept), Present::Keep(&present), change);
    assert_eq!(sent.unwrap().version, 2);

    server.renames(&opened, "Theirs");
    let (opened, kept) = opens(kept, &server.everything);

    assert_eq!(name_of(&opened), Some("Theirs"));
    let present = server.everything.records[0].clone();
    let change = Change::Settings(settings("Mine"));
    let sent = server.writes((&opened, &kept), Present::Keep(&present), change);
    assert_eq!(sent.unwrap().version, 3);
}

#[test]
fn nothing_is_written_over_a_record_that_was_put_back() {
    let mut server = Server::new();
    let (opened, kept) = opens(kept(), &server.everything);
    let old = server.renames(&opened, "The Attic");
    let (opened, kept) = opens(kept, &server.everything);
    let mut writes = |present: Present<'_>| {
        let change = Change::Settings(settings("New"));
        server.writes((&opened, &kept), present, change)
    };

    // The server would take only version 2, or 1, which other devices refuse as this
    // one does. Not even whoever wants to lose something can write that.
    let older = Err(Rejected::Unread(Unread::Older));
    assert_eq!(writes(Present::Keep(&old)), older);
    assert_eq!(writes(Present::Replace(&old)), older);
    let missing = Err(Rejected::Unread(Unread::Missing));
    assert_eq!(writes(Present::None), missing);
}

/// The next version is one that every device takes, so a person can go on from there.
/// But nothing that was in the false record comes along.
#[test]
fn a_swapped_record_is_replaced_without_what_is_in_it() {
    let mut server = Server::new();
    let (opened, kept) = opens(kept(), &server.everything);
    let me = kept.bundle.member;
    let away = |away| Change::Away { of: me, away };
    let first = server.everything.records[1].clone();
    let present = Present::Keep(&first);
    let mine = server
        .writes((&opened, &kept), present, away(true))
        .unwrap();
    let swapped = server
        .writes((&opened, &kept), present, away(false))
        .unwrap();
    server.everything.records[1] = mine;
    let (opened, kept) = opens(kept, &server.everything);

    let refused = server.writes((&opened, &kept), Present::Keep(&swapped), away(true));
    assert_eq!(refused, Err(Rejected::Unread(Unread::Swapped)));
    let replaced = server.writes((&opened, &kept), Present::Replace(&swapped), away(true));
    server.everything.records[1] = replaced.unwrap();

    assert_eq!(server.everything.records[1].version, 3);
    let (opened, _) = opens(kept, &server.everything);
    let alex = &opened.household.members[0];
    assert_eq!((&alex.profile, alex.away), (&None, true));
    assert_eq!(opened.household.ignored, []);
}

#[test]
fn a_higher_version_under_an_older_key_can_be_replaced() {
    let mut server = Server::new();
    let (before, _) = opens(kept(), &server.everything);
    server.renames(&before, "Mine");
    let first = server.renames(&before, "All mine");
    let false_one = server.puts(first);
    server.brings_a_new_key();
    let (after, _) = opens(kept(), &server.everything);
    server.renames(&after, "The Attic");
    let (opened, kept) = opens(kept(), &server.everything);
    let mut writes = |present: Present<'_>| {
        let change = Change::Settings(settings("New"));
        server.writes((&opened, &kept), present, change)
    };

    assert_eq!((false_one.version, false_one.key), (3, 1));
    let kept_as_is = writes(Present::Keep(&false_one));
    assert_eq!(kept_as_is, Err(Rejected::Unread(Unread::Older)));
    let replaced = writes(Present::Replace(&false_one)).unwrap();
    assert_eq!((replaced.version, replaced.key), (4, 2));
}

#[test]
fn a_missing_record_stays_remembered() {
    let mut server = Server::new();
    let (opened, kept) = opens(kept(), &server.everything);
    let old = server.renames(&opened, "The Attic");
    let (_, kept) = opens(kept, &server.everything);

    let hidden = server.everything.records.remove(0);
    let (opened, kept) = opens(kept, &server.everything);
    assert_eq!(fault_of(&opened), Some(Unread::Missing));

    server.everything.records.insert(0, hidden);
    server.puts(old);
    let (opened, _) = opens(kept, &server.everything);
    assert_eq!(fault_of(&opened), Some(Unread::Older));
}

/// A server could otherwise claim the highest version there is, and the device would
/// never take the right record again.
#[test]
fn what_nobody_signed_is_not_remembered() {
    let mut server = Server::new();
    let (opened, mut kept) = opens(kept(), &server.everything);
    let (household, slot) = (opened.roster.household(), Slot::Household);
    let key = opened.keys.newest();
    let last = u32::MAX;
    let garbage = SealedRecord {
        slot,
        version: last,
        key: last,
        sealed: vec![0; STEP],
    };
    // Whoever has the household key can make this one.
    let empty = SealedRecord::seal(household, slot, last, key, &[], &mut server.rng);
    let right = server.everything.records[0].clone();

    for (false_one, why) in [(garbage, Unread::OtherList(None)), (empty, Unread::Broken)] {
        server.puts(false_one);
        let opened;
        (opened, kept) = opens(kept, &server.everything);
        assert_eq!(fault_of(&opened), Some(why));
    }

    server.puts(right);
    let (opened, _) = opens(kept, &server.everything);
    assert_eq!(name_of(&opened), Some("Home"));
}

#[test]
fn a_list_without_the_last_known_entry_is_refused_and_the_keys_stay() {
    let mut server = Server::new();
    let before = server.everything.clone();
    server.adds_kim();
    let (_, mut kept) = opens(kept(), &server.everything);
    let bytes = kept.to_bytes();

    let mut without_locks = server.everything.clone();
    without_locks.locks.clear();
    let elsewhere = Server::with(message_of(&OTHER_HOME)).everything;
    let mut nothing = before.clone();
    nothing.entries.clear();
    for (given, why) in [
        (before, NotOpened::OtherList),
        (without_locks, NotOpened::NoKey),
        (elsewhere, NotOpened::List(Refused::Broken)),
        (nothing, NotOpened::List(Refused::Broken)),
    ] {
        let Err((refused, still)) = kept.open(&given) else {
            panic!("opened in spite of {why:?}");
        };
        assert_eq!(refused, why);
        kept = still;
        assert_eq!(kept.to_bytes(), bytes, "{why:?}");
    }

    let (opened, _) = opens(kept, &server.everything);
    assert_eq!(opened.roster.number(), 2);
}

#[test]
fn what_a_device_keeps_has_a_form_that_never_changes() {
    let fingerprint_of_nothing = crate::crypto::fingerprint("ritournelle/v1/seen-record", b"");
    let bytes = [
        // The format, then two records: whose, the version, the number of the key and
        // the fingerprint.
        &[1, 2][..],
        &[0, 0xac, 0x02, 2],
        &fingerprint_of_nothing,
        &[1],
        &[5; 16],
        &[1, 1],
        &[9; 32],
        // The household, the member, the secret, the anchor and the place.
        &[4; 16],
        &[5; 16],
        &[6; 32],
        &[7; 32],
        &[0, 0, 1, 0],
        &[8; 32],
    ]
    .concat();
    let read = |bytes: &[u8]| Kept::from_bytes(bytes).map(|kept| kept.to_bytes());

    assert_eq!(read(&bytes).unwrap()[..], bytes);
    let kept = Kept::from_bytes(&bytes).ok().unwrap();
    assert_eq!(kept.bundle.household, Id::from_bytes([4; 16]));
    assert_eq!(kept.bundle.member, Id::from_bytes([5; 16]));
    assert_eq!(kept.bundle.secret.to_bytes(), &[6; 32]);
    assert_eq!(kept.bundle.since.number, 256);
    let record = |version, key| SealedRecord {
        slot: Slot::Household,
        version,
        key,
        sealed: Vec::new(),
    };
    let (older, swapped) = (Some(Unread::Older), Some(Unread::Swapped));
    for (version, key, fault) in [
        (300, 2, None),
        (301, 2, None),
        (301, 3, None),
        (299, 2, older),
        (299, 3, older),
        (300, 1, older),
        (301, 1, older),
        (300, 3, swapped),
    ] {
        let fault_of = kept.seen.fault_of(&record(version, key));
        assert_eq!(fault_of, fault, "{version} {key}");
    }
    let mut other = record(300, 2);
    other.sealed.push(0);
    assert_eq!(kept.seen.fault_of(&other), swapped);

    let refused = |bytes: &[u8], why| assert_eq!(read(bytes).err(), Some(why));
    for length in 0..bytes.len() {
        refused(&bytes[..length], Refused::Broken);
    }
    refused(&[&bytes[..], &[0]].concat(), Refused::Broken);
    refused(&[&[0], &bytes[1..]].concat(), Refused::Broken);
    // Whatever follows, as it cannot be known.
    refused(&[&[2], &bytes[1..]].concat(), Refused::TooNew);
    refused(&[2], Refused::TooNew);
    // The same record twice.
    let one = [&[0, 1, 1][..], &[9; 32]].concat();
    let twice = [&[1, 2][..], &one, &one, &bytes[bytes.len() - 132..]].concat();
    refused(&twice, Refused::Broken);
}

/// Signs in on a new device with what the server has, and opens everything.
fn opens_with(means: Means, key: &UnlockKey, lock: &[u8]) -> Opened {
    let server = Server::new();
    let Bundle {
        household, member, ..
    } = kept().bundle;
    let bundle = unlock(household, member, means, key, lock).unwrap();
    let seen = Seen::default();
    opens(Kept { bundle, seen }, &server.everything).0
}

#[test]
fn a_household_set_up_opens_again_with_its_password_and_its_recovery_code() {
    let set_up = message_of(&HOME);
    let (proof, by_password) = from_password(&set_up.user_name, PASSWORD, &set_up.work).unwrap();
    let by_code = HOME.code.parse::<RecoveryCode>().unwrap().unlock_key();

    assert_eq!(proof.as_bytes(), set_up.proof.as_bytes());
    for (means, key, lock) in [
        (Means::Password, by_password, &set_up.password_lock),
        (Means::Recovery, by_code, &set_up.recovery_lock),
    ] {
        let opened = opens_with(means, &key, lock);
        assert_eq!(opened.household.settings, Some(settings("Home")));
        let [alex] = &opened.household.members[..] else {
            panic!("{:?}", opened.household.members);
        };
        assert_eq!(alex.profile, Some(profile("Alex")));
        assert_eq!((alex.role, alex.login), (Role::Manager, true));
        assert_eq!(opened.household.ignored, []);
    }
}

#[test]
fn a_set_up_is_sent_again_as_the_same_bytes() {
    let mut rng = NotRandom::default();
    let (user_name, home) = (sam(), settings("Home"));
    let made = set_up(home, profile("Alex"), user_name, PASSWORD, &mut rng);
    let (draft, _) = made.ok().unwrap();
    let send = |code| draft.message(code, &phone()).to_bytes();

    assert!(send("ABCD") == HOME.message);
    assert!(send("ABCD") == send("ABCD"));
    // After a mistake in the code, nothing else is another.
    let mut corrected = SetUp::from_bytes(&send("EFGH")).unwrap();
    assert_eq!(corrected.code, "EFGH");
    corrected.code = "ABCD".to_owned();
    assert!(corrected.to_bytes() == HOME.message);
}

#[test]
fn nothing_that_opens_a_household_is_sent() {
    let Kept { bundle, .. } = kept();
    let code: String = HOME.code.replace('-', "");
    let secrets = [
        PASSWORD.as_bytes(),
        HOME.code.as_bytes(),
        code.as_bytes(),
        bundle.secret.to_bytes(),
        b"Alex",
        b"Home",
    ];
    let holds = |bytes: &[u8], secret: &[u8]| bytes.windows(secret.len()).any(|at| at == secret);

    for secret in secrets {
        assert!(!holds(&HOME.message, secret));
    }
    // Only the member's keys are kept.
    for secret in [secrets[0], secrets[1], secrets[2]] {
        assert!(!holds(&HOME.kept, secret));
    }
}

#[test]
fn each_household_has_secrets_of_its_own() {
    let (one, other) = (message_of(&HOME), message_of(&OTHER_HOME));
    let bundles = [&HOME, &OTHER_HOME].map(|made| Kept::from_bytes(&made.kept).ok().unwrap());
    let [first, second] = bundles.map(|kept| kept.bundle);

    assert_ne!(first.household, second.household);
    assert_ne!(first.member, second.member);
    assert_ne!(first.household, first.member);
    assert_ne!(first.secret.to_bytes(), second.secret.to_bytes());
    assert_ne!(one.work.salt, other.work.salt);
    assert_ne!(one.proof.as_bytes(), other.proof.as_bytes());
    assert_ne!(HOME.code, OTHER_HOME.code);
}

#[test]
fn nothing_is_set_up_under_a_name_that_cannot_be_one() {
    let try_set_up = |settings, profile| {
        let mut rng = NotRandom::default();
        set_up(settings, profile, sam(), PASSWORD, &mut rng).err()
    };
    let nowhere = Settings {
        time_zone: String::new(),
        ..settings("Home")
    };

    for (settings, profile, why) in [
        (
            settings(""),
            profile("Alex"),
            NotSetUp::Settings(Rejected::BadName),
        ),
        (
            nowhere,
            profile("Alex"),
            NotSetUp::Settings(Rejected::BadTimeZone),
        ),
        (
            settings("Home"),
            profile(" "),
            NotSetUp::Profile(Rejected::BadName),
        ),
    ] {
        assert_eq!(try_set_up(settings, profile), Some(why));
    }
}

/// What the server says of a set-up in which something is another.
type Case<'a> = (&'a str, Refused, &'a dyn Fn(&mut SetUp));

#[test]
fn a_set_up_that_lacks_something_is_refused() {
    let set_up = message_of(&HOME);
    let roster = set_up.check(NOW).unwrap();
    let bundle = kept().bundle;
    assert_eq!(roster.household(), bundle.household);
    assert_eq!(
        (roster.anchor(), roster.place()),
        (bundle.anchor, bundle.since)
    );
    assert_eq!(set_up.password_lock.len(), sealed_length(132));

    let mut server = Server::new();
    server.adds_kim();
    let second_entry = server.everything.entries[1].clone();
    let kims = server.everything.records[2].clone();
    let other = || message_of(&OTHER_HOME);
    let cases: &[Case<'_>] = &[
        ("no password lock", Refused::Broken, &|s| {
            s.password_lock.clear()
        }),
        ("a longer password lock", Refused::Broken, &|s| {
            s.password_lock.push(0)
        }),
        ("no recovery lock", Refused::Broken, &|s| {
            s.recovery_lock.clear()
        }),
        ("a longer recovery lock", Refused::Broken, &|s| {
            s.recovery_lock.push(0)
        }),
        ("too little memory", Refused::Broken, &|s| {
            s.work.memory_kib -= 1
        }),
        ("too few passes", Refused::Broken, &|s| s.work.passes -= 1),
        // A device would do these, but none asks for them today.
        ("more memory", Refused::Broken, &|s| s.work.memory_kib += 1),
        ("more passes", Refused::Broken, &|s| s.work.passes += 1),
        ("a password lock in another form", Refused::Broken, &|s| {
            s.password_lock[0] += 1;
        }),
        ("a recovery lock in another form", Refused::Broken, &|s| {
            s.recovery_lock[0] = 0;
        }),
        ("a code that is too long", Refused::Broken, &|s| {
            s.code = "é".repeat(65);
        }),
        ("no entry", Refused::Broken, &|s| {
            s.founding.entry.entry.clear()
        }),
        ("a false signature", Refused::Broken, &|s| {
            s.founding.entry.signature = other().founding.entry.signature;
        }),
        ("an entry that founds nothing", Refused::Broken, &|s| {
            s.founding.entry = second_entry.clone();
        }),
        ("no key", Refused::Broken, &|s| s.founding.locks.clear()),
        ("a key for someone else", Refused::Broken, &|s| {
            s.founding.locks[0].0 = kim()
        }),
        ("an older key", Refused::Broken, &|s| {
            s.founding.older = vec![Older {
                number: 1,
                sealed_with: 1,
                sealed: vec![0; sealed_length(32)],
            }];
        }),
        ("a record of someone else", Refused::Broken, &|s| {
            s.founding.record = Some(kims.clone());
        }),
        ("a removal", Refused::Broken, &|s| s.founding.forget = true),
        ("the founding of another household", Refused::Broken, &|s| {
            s.founding = other().founding;
        }),
        ("the profile of another household", Refused::Broken, &|s| {
            s.profile = other().profile;
        }),
        ("no profile", Refused::Broken, &|s| {
            s.profile = s.settings.clone()
        }),
        ("no settings", Refused::Broken, &|s| {
            s.settings = s.profile.clone()
        }),
        ("cut settings", Refused::Broken, &|s| {
            s.settings.sealed.pop();
        }),
        ("a cut profile", Refused::Broken, &|s| {
            s.profile.sealed.pop();
        }),
        ("later settings", Refused::OutOfDate, &|s| {
            s.settings.version = 2
        }),
        ("a later profile", Refused::OutOfDate, &|s| {
            s.profile.version = 2
        }),
        ("settings under another key", Refused::OutOfDate, &|s| {
            s.settings.key = 2
        }),
        ("a profile under another key", Refused::OutOfDate, &|s| {
            s.profile.key = 2
        }),
    ];
    let mut longest = message_of(&HOME);
    longest.code = "é".repeat(64);
    assert!(longest.check(NOW).is_ok());
    for (what, why, change) in cases {
        let mut wrong = message_of(&HOME);
        change(&mut wrong);
        assert_eq!(wrong.check(NOW), Err(*why), "{what}");
    }
}

/// The server cannot see this, as both are sealed. The device can.
#[test]
fn the_settings_of_another_household_do_not_open() {
    let mut set_up = message_of(&HOME);
    set_up.settings = message_of(&OTHER_HOME).settings;
    assert!(set_up.check(NOW).is_ok());

    let server = Server::with(set_up);
    let new_device = Kept {
        seen: Seen::default(),
        ..kept()
    };

    // The one that made the household knows what it made.
    for (device, why) in [(new_device, Unread::Broken), (kept(), Unread::Swapped)] {
        let (opened, _) = opens(device, &server.everything);
        assert_eq!(name_of(&opened), None);
        assert_eq!(fault_of(&opened), Some(why));
    }
}
