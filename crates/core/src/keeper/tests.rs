//! The steps of `keeper`, against a server that gives what it wants.

use std::sync::LazyLock;

use rand_core::Rng;

use super::*;
use crate::Wanted;
use crate::crypto::test_random::NotRandom;
use crate::wire::{SetUp, SignIn, SignedIn, Submitted};

const PASSWORD: &str = "correct horse battery staple";
const PHONE: &str = "Firefox, Android";
const NOW: i64 = 1_800_000_000;

// A password takes its real work, which is long, so what needs one is made once.
static HOME: LazyLock<Founding> = LazyLock::new(|| found(&mut NotRandom::default()));
static ATTEMPT: LazyLock<Attempt> =
    LazyLock::new(|| Attempt::new("sam", PASSWORD, &set_up(&HOME).work.to_bytes()).unwrap());

fn settings() -> Settings {
    Settings {
        name: "Home".to_owned(),
        time_zone: "Europe/Paris".to_owned(),
        first_day: 1,
    }
}

fn found(rng: &mut NotRandom) -> Founding {
    Founding::new(settings(), "Sam", "sam", PASSWORD, rng).unwrap()
}

/// Bytes that `NotRandom` gives after all that a founding needs.
fn other_random() -> NotRandom {
    let mut rng = NotRandom::default();
    rng.fill_bytes(&mut [0; 32 * 100]);
    rng
}

fn set_up(founding: &Founding) -> SetUp {
    SetUp::from_bytes(&founding.message("ABCD", PHONE).unwrap()).unwrap()
}

/// What an honest server gives right after the founding.
fn everything(founding: &Founding) -> Everything {
    let sent = set_up(founding);
    Everything {
        entries: vec![sent.founding.entry],
        locks: vec![(1, sent.founding.locks[0].1.clone())],
        older: Vec::new(),
        records: vec![sent.settings, sent.profile],
    }
}

/// The same once Kim was added by name.
fn with_kim() -> Everything {
    let mut given = everything(&HOME);
    let kept = Kept::from_bytes(&HOME.kept()).ok().unwrap();
    let (opened, kept) = kept.open(&given).ok().unwrap();
    let (member, secret) = (kept.bundle.member, &kept.bundle.secret);
    let wanted = Wanted::Add {
        member: Id::from_bytes([3; 16]),
        profile: Profile {
            name: "Kim".to_owned(),
        },
    };
    let (roster, keys) = (&opened.roster, &opened.keys);
    let rng = &mut other_random();
    let added = Submitted::make(roster, keys, member, secret, &wanted, NOW, rng).unwrap();
    given.entries.push(added.entry);
    given.records.extend(added.record);
    given
}

fn signed_in(lock: Vec<u8>) -> Vec<u8> {
    let bundle = Kept::from_bytes(&HOME.kept()).ok().unwrap().bundle;
    SignedIn {
        household: bundle.household,
        member: bundle.member,
        lock,
    }
    .to_bytes()
}

fn names(shown: &Shown) -> Vec<(Option<&str>, bool)> {
    let members = shown.members.iter();
    members
        .map(|member| (member.name.as_deref(), member.manager))
        .collect()
}

fn fault<T>(result: Result<T, Fault>) -> Option<Fault> {
    result.err()
}

#[test]
fn a_household_that_was_just_made_opens() {
    let (shown, kept) = open(&HOME.kept(), &everything(&HOME).to_bytes()).unwrap();

    let settings = shown.settings.as_ref().unwrap();
    assert_eq!(
        (&*settings.name, &*settings.time_zone),
        ("Home", "Europe/Paris")
    );
    assert_eq!(settings.first_day, 1);
    assert_eq!(names(&shown), [(Some("Sam"), true)]);
    assert_eq!(shown.members[0].id, shown.me);
    assert_eq!(shown.unread, []);
    // Nothing new was seen.
    assert_eq!(kept[..], HOME.kept()[..]);
}

#[test]
fn a_set_up_is_the_same_each_time() {
    let sent = HOME.message("ABCD", PHONE).unwrap();

    assert_eq!(HOME.message("ABCD", PHONE).unwrap(), sent);
    assert_eq!(set_up(&HOME).code, "ABCD");
    let code = HOME.recovery_code();
    assert_eq!(code.len(), 28 + 6);
    assert!(code.parse::<RecoveryCode>().is_ok());
}

#[test]
fn whoever_set_up_the_household_can_sign_in_with_the_same_proof() {
    let set_up = set_up(&HOME);

    let sent = SignIn::from_bytes(&HOME.sign_in(PHONE).unwrap()).unwrap();

    assert_eq!(sent.user_name, set_up.user_name);
    assert_eq!(sent.proof.as_bytes(), set_up.proof.as_bytes());
    assert_eq!(sent.device, set_up.device);
}

#[test]
fn a_new_device_signs_in_and_opens_the_household() {
    let set_up = set_up(&HOME);
    let sent = SignIn::from_bytes(&ATTEMPT.message(PHONE).unwrap()).unwrap();
    assert_eq!(sent.proof.as_bytes(), set_up.proof.as_bytes());

    let kept = ATTEMPT.unlock(&signed_in(set_up.password_lock)).unwrap();
    let (shown, kept) = open(&kept, &everything(&HOME).to_bytes()).unwrap();

    assert_eq!(names(&shown), [(Some("Sam"), true)]);
    assert_eq!(kept[..], HOME.kept()[..]);
}

#[test]
fn a_password_locks_again_once_the_list_has_gone_on() {
    let (first, rng) = (set_up(&HOME).password_lock, &mut other_random());
    let fresh = ATTEMPT.unlock(&signed_in(first)).unwrap();
    let (_, same) = open(&fresh, &everything(&HOME).to_bytes()).unwrap();
    let (shown, later) = open(&fresh, &with_kim().to_bytes()).unwrap();
    assert_eq!(names(&shown), [(Some("Sam"), true), (Some("Kim"), false)]);

    assert_eq!(ATTEMPT.lock_again(&fresh, &same, rng), Ok(None));

    let sent = ATTEMPT.lock_again(&fresh, &later, rng).unwrap().unwrap();
    let sent = PasswordLock::from_bytes(&sent).unwrap();
    assert_eq!(sent.check(), Ok(()));
    // The next new device takes no list without Kim.
    let next = ATTEMPT.unlock(&signed_in(sent.lock)).unwrap();
    let older = open(&next, &everything(&HOME).to_bytes());
    assert_eq!(fault(older).map(Fault::code), Some("out_of_step"));
    assert!(open(&next, &with_kim().to_bytes()).is_ok());
}

/// The keys as a password gives them, locked before Kim came: they do not tell what is
/// missing.
fn fresh() -> Zeroizing<Vec<u8>> {
    let lock = set_up(&HOME).password_lock;
    ATTEMPT.unlock(&signed_in(lock)).unwrap()
}

/// What a device knows from now on that signs in where it `knew` this, and `accepted`
/// that.
fn signs_in(given: &Everything, knew: Option<&[u8]>, accepted: &[u8]) -> Result<Vec<u8>, Fault> {
    let opened = open_new(&fresh(), &given.to_bytes(), knew, accepted);
    opened.map(|(_, kept)| known(&kept).unwrap())
}

fn place(given: &Everything) -> Place {
    let last = given.entries.last().unwrap();
    Place {
        number: given.entries.len().try_into().unwrap(),
        fingerprint: last.fingerprint(),
    }
}

#[test]
fn what_a_device_knew_outlives_its_keys() {
    let (first, later) = (everything(&HOME), with_kim());
    let knew = signs_in(&later, None, &[]).unwrap();

    assert!(signs_in(&first, None, &[]).is_ok());
    assert_eq!(signs_in(&later, Some(&knew), &[]), Ok(knew.clone()));
    let asked = signs_in(&first, Some(&knew), &[]).unwrap_err();
    let expected = Fault::OutOfStep(Offer {
        place: place(&first),
        missing: 1,
    });
    assert_eq!(asked, expected);

    // Someone decided that it is right, and this is what the device knows from now on.
    let older = signs_in(&first, Some(&knew), &asked.offered().unwrap()).unwrap();
    assert_ne!(older, knew);
    assert!(signs_in(&first, Some(&older), &[]).is_ok());
    assert!(signs_in(&later, Some(&older), &[]).is_ok());
}

#[test]
fn a_yes_is_for_the_list_that_was_asked_about_and_no_other() {
    let (first, later) = (everything(&HOME), with_kim());
    let after_kim = signs_in(&later, None, &[]).unwrap();
    let mut much_later = form::read::<Known>(KNOWN_FORMAT, &after_kim).ok().unwrap();
    much_later.since = Place {
        number: 5,
        fingerprint: [7; 32],
    };
    let knew = form::write(KNOWN_FORMAT, &much_later);
    let asked = |given: &Everything, accepted: &[u8]| {
        let refused = signs_in(given, Some(&knew), accepted).unwrap_err();
        (refused.offered().unwrap(), refused.missing())
    };

    let (yes, missing) = asked(&later, &[]);
    assert_eq!(missing, 3);
    // The server gives another list than the one that the person said yes to.
    let (other, missing) = asked(&first, &yes);
    assert_eq!(missing, 4);
    assert_ne!(other, yes);
    assert_eq!(asked(&later, &yes[1..]).0, yes);
    assert_eq!(asked(&later, &other).0, yes);
    assert!(signs_in(&later, Some(&knew), &yes).is_ok());

    // A list that is as long, but another one, lacks at least the last change.
    much_later.since.number = 2;
    let knew = form::write(KNOWN_FORMAT, &much_later);
    let forked = signs_in(&later, Some(&knew), &[]).unwrap_err();
    assert_eq!(forked.missing(), 1);
}

#[test]
fn another_household_takes_the_place_of_a_known_one_only_after_a_yes() {
    let given = everything(&HOME);
    let elsewhere = known(&found(&mut other_random()).kept()).unwrap();
    let anchor = Kept::from_bytes(&HOME.kept()).ok().unwrap().bundle.anchor.0;

    let asked = signs_in(&given, Some(&elsewhere), &[]).unwrap_err();
    assert_eq!(asked, Fault::NewHousehold(anchor));
    assert_eq!(asked.missing(), 0);
    let yes = asked.offered().unwrap();
    let own = signs_in(&given, Some(&elsewhere), &yes).unwrap();
    assert!(signs_in(&given, Some(&own), &[]).is_ok());

    // A yes to a household is none to an older list of it.
    let knew = signs_in(&with_kim(), None, &[]).unwrap();
    let older = signs_in(&given, Some(&knew), &yes).unwrap_err();
    assert_eq!(older.code(), "out_of_step");

    // What is spoilt does not count, as nobody could sign in here any more.
    assert!(signs_in(&given, Some(&elsewhere[..9]), &[]).is_ok());
    assert!(signs_in(&given, Some(&[]), &[]).is_ok());
    let newer = [&[2][..], &elsewhere[1..]].concat();
    assert_eq!(signs_in(&given, Some(&newer), &[]), Err(Fault::TooNew));
}

#[test]
fn nobody_is_asked_about_a_list_that_lacks_what_came_with_the_keys() {
    // An honest server that was restored has the keys and the list of one moment.
    let (_, later) = open(&HOME.kept(), &with_kim().to_bytes()).unwrap();
    let given = everything(&HOME).to_bytes();

    let refused = fault(open_new(&later, &given, None, &[]));
    assert_eq!(refused, Some(Fault::Damaged));
}

#[test]
fn what_a_device_knows_holds_no_secret_and_has_a_form_that_never_changes() {
    let bundle = Kept::from_bytes(&HOME.kept()).ok().unwrap().bundle;
    let (founding, place) = (bundle.anchor.0, bundle.since.fingerprint);

    let expected = [&[1][..], &founding, &[1], &place].concat();
    assert_eq!(known(&HOME.kept()), Ok(expected));
}

#[test]
fn a_lock_of_another_password_does_not_open() {
    let mut lock = set_up(&HOME).password_lock;
    lock[100] ^= 1;
    let refused = |bytes: &[u8]| fault(ATTEMPT.unlock(bytes));

    assert_eq!(refused(&signed_in(lock)), Some(Fault::Lock));
    let whole = signed_in(set_up(&HOME).password_lock);
    assert_eq!(refused(&whole[..99]), Some(Fault::Damaged));
    let newer = [&[2][..], &whole[1..]].concat();
    assert_eq!(refused(&newer), Some(Fault::TooNew));
}

#[test]
fn what_does_not_fit_is_told_and_opens_nothing() {
    let (_, kept) = open(&HOME.kept(), &with_kim().to_bytes()).unwrap();
    let refused = |given: &[u8]| fault(open(&kept, given));

    // From before the last change that this device knows.
    let older = everything(&HOME);
    let offered = Fault::OutOfStep(Offer {
        place: place(&older),
        missing: 1,
    });
    assert_eq!(refused(&older.to_bytes()), Some(offered));

    let elsewhere = found(&mut other_random());
    let elsewhere = everything(&elsewhere).to_bytes();
    assert_eq!(refused(&elsewhere), Some(Fault::OtherHousehold));

    let mut without_keys = with_kim();
    without_keys.locks.clear();
    assert_eq!(refused(&without_keys.to_bytes()), Some(Fault::Damaged));
    let mut empty = with_kim();
    empty.entries.clear();
    assert_eq!(refused(&empty.to_bytes()), Some(Fault::Damaged));

    let whole = with_kim().to_bytes();
    assert_eq!(refused(&whole[..99]), Some(Fault::Damaged));
    assert_eq!(
        refused(&[&[2][..], &whole[1..]].concat()),
        Some(Fault::TooNew)
    );

    // What is kept may come from another version too, or be spoilt.
    let newer = [&[2][..], &kept[1..]].concat();
    assert_eq!(fault(open(&newer, &whole)), Some(Fault::TooNew));
    assert_eq!(fault(open(&kept[..99], &whole)), Some(Fault::Damaged));
}

#[test]
fn what_cannot_be_read_is_told_with_whose_it_is() {
    let mut given = with_kim();
    // The record of the household is damaged, and Sam's is not there.
    given.records[0].sealed[99] ^= 1;
    given.records.remove(1);
    let (shown, _) = open(&HOME.kept(), &given.to_bytes()).unwrap();

    assert_eq!(shown.settings, None);
    assert_eq!(names(&shown), [(None, true), (Some("Kim"), false)]);
    let unread = |of: Option<&str>, why| UnreadShown {
        of: of.map(str::to_owned),
        why,
        by: None,
    };
    // Not "broken", as this device has seen another record of the same version.
    let expected = [unread(None, "swapped"), unread(Some(&shown.me), "missing")];
    assert_eq!(shown.unread, expected);
}

#[test]
fn every_reason_not_to_read_something_has_a_code_of_its_own() {
    let someone = Id::from_bytes([5; 16]);
    let all = [
        (Unread::Older, "older"),
        (Unread::Swapped, "swapped"),
        (Unread::OtherList(None), "other_list"),
        (Unread::MissingKey, "missing_key"),
        (Unread::OlderList, "older_list"),
        (Unread::TooNew, "too_new"),
        (Unread::Broken, "broken"),
        (Unread::Missing, "missing"),
    ];
    for (why, code) in all {
        let shown = UnreadShown::new(Slot::Member(someone), why);
        assert_eq!((shown.why, shown.by), (code, None));
        assert_eq!(shown.of, Some(someone.to_string()));
    }
    let named = UnreadShown::new(Slot::Household, Unread::OtherList(Some(someone)));
    assert_eq!((named.of, named.by), (None, Some(someone.to_string())));
}

#[test]
fn what_cannot_be_used_is_told_before_the_long_work() {
    let rng = &mut other_random();
    let mut refused =
        |settings, name, user_name| fault(Founding::new(settings, name, user_name, PASSWORD, rng));
    let with = |name: &str, time_zone: &str, first_day| Settings {
        name: name.to_owned(),
        time_zone: time_zone.to_owned(),
        first_day,
    };

    assert_eq!(refused(settings(), "Sam", "Sam"), Some(Fault::UserName));
    assert_eq!(refused(settings(), " ", "sam"), Some(Fault::MemberName));
    let unnamed = with("", "Europe/Paris", 1);
    assert_eq!(refused(unnamed, "Sam", "sam"), Some(Fault::HouseholdName));
    for wrong in [with("Home", "", 1), with("Home", "Europe/Paris", 8)] {
        assert_eq!(refused(wrong, "Sam", "sam"), Some(Fault::Settings));
    }

    assert_eq!(fault(ask_work("s am")), Some(Fault::UserName));
    assert_eq!(fault(HOME.message("ABCD", "")), Some(Fault::Failed));
    let work = set_up(&HOME).work;
    let attempt = |work: Work| fault(Attempt::new("sam", PASSWORD, &work.to_bytes()));
    let too_little = Work { passes: 1, ..work };
    assert_eq!(attempt(too_little), Some(Fault::Damaged));
    let too_much = Work {
        memory_kib: u32::MAX,
        ..work
    };
    assert_eq!(attempt(too_much), Some(Fault::TooLittleMemory));
}

#[test]
fn every_fault_has_a_code_of_its_own() {
    let offer = Offer {
        place: place(&everything(&HOME)),
        missing: 1,
    };
    let codes = [
        (Fault::UserName, "bad_user_name"),
        (Fault::HouseholdName, "bad_household_name"),
        (Fault::MemberName, "bad_name"),
        (Fault::Settings, "bad_settings"),
        (Fault::TooLittleMemory, "too_little_memory"),
        (Fault::Lock, "lock"),
        (Fault::OtherHousehold, "other_household"),
        (Fault::OutOfStep(offer), "out_of_step"),
        (Fault::NewHousehold([1; 32]), "new_household"),
        (Fault::TooNew, "too_new"),
        (Fault::Damaged, "damaged"),
        (Fault::Failed, "failed"),
    ];
    for (fault, code) in codes {
        assert_eq!(fault.code(), code);
    }
}
