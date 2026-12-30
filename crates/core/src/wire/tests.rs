//! The tests of `wire`.

use std::sync::LazyLock;

use super::*;
use crate::crypto::Signature;
use crate::crypto::test_random::NotRandom;
use crate::device::{DeviceName, NotADeviceName};
use crate::household::{Change, Present};
use crate::keys::LinkSecret;
use crate::record::tests::{ALEX, KIM, NOBODY, SAM, id, keys_of, name, slot_of};
use crate::record::{STEP, Unread};
use crate::{NotMade, Profile, Rejected, Role, Wanted};

const HOUSEHOLD: u8 = 100;
/// Invitations: one that is used, one that stays open, and one more.
const USED: u8 = 21;
const OPEN: u8 = 22;
const MORE: u8 = 23;
/// When everything is made, and when the invitations end.
const NOW: i64 = 1_800_000_000;
const EXPIRES: i64 = NOW + INVITATION_TIME;

static LINKS: LazyLock<Vec<LinkSecret>> = LazyLock::new(|| {
    let secrets = [USED, OPEN, MORE].map(|n| LinkSecret::from_slice(&[n; 32]).unwrap());
    secrets.into()
});

fn link(n: u8) -> &'static LinkSecret {
    &LINKS[usize::from(n - USED)]
}

/// What an honest server has of a household, with the locks of everyone.
#[derive(Clone)]
struct Stored {
    everything: Everything,
    locks: Vec<(Id, u32, Vec<u8>)>,
    roster: Roster,
}

/// Alex, who is the manager and has a name, Kim without a login, Sam, who came in
/// with a link and so brought key 2, and an open invitation.
static HOME: LazyLock<Stored> = LazyLock::new(|| {
    let mut rng = NotRandom::default();
    let founded = Submitted::found(id(HOUSEHOLD), id(ALEX), keys_of(ALEX), &mut rng);
    let (roster, _, founding) = founded.unwrap();
    let mut home = Stored {
        everything: Everything {
            entries: Vec::new(),
            locks: Vec::new(),
            older: Vec::new(),
            records: Vec::new(),
        },
        locks: Vec::new(),
        roster,
    };
    home.stores(founding);
    home.does(ALEX, &add(KIM));
    // Without a name, so that the tests see what a missing record does.
    home.everything.records.clear();
    home.does(ALEX, &invite(USED));
    home.joins(USED, SAM);
    home.does(ALEX, &invite(OPEN));
    let opened = home.opens(ALEX);
    let named = writes(&opened, Present::None, ALEX, name(ALEX, "Alex"));
    home.everything.records.push(named.unwrap());
    home
});

/// The same with Sam as a manager too.
static OF_TWO_MANAGERS: LazyLock<Stored> = LazyLock::new(|| {
    let mut home = HOME.clone();
    home.does(ALEX, &role(SAM, Role::Manager));
    home
});

fn add(member: u8) -> Wanted<'static> {
    Wanted::Add {
        member: id(member),
        profile: Profile { name: "New".into() },
    }
}

fn invite(invitation: u8) -> Wanted<'static> {
    Wanted::Invite {
        invitation: id(invitation),
        to: None,
        link: link(invitation),
    }
}

fn cancel(invitation: u8) -> Wanted<'static> {
    Wanted::CancelInvitation {
        invitation: id(invitation),
    }
}

fn role(of: u8, to: Role) -> Wanted<'static> {
    Wanted::ChangeRole { of: id(of), to }
}

fn remove(of: u8) -> Wanted<'static> {
    let forget = false;
    Wanted::Remove { of: id(of), forget }
}

fn renew(by: u8) -> Wanted<'static> {
    Wanted::RenewKeys {
        new: keys_of(by + 10),
    }
}

fn anchor() -> Anchor {
    HOME.roster.anchor()
}

/// All that a device knows of the list at first.
fn founding() -> Place {
    HOME.roster.place_of(1)
}

fn writes(
    opened: &Opened,
    present: Present<'_>,
    by: u8,
    change: Change,
) -> Result<SealedRecord, Rejected> {
    let mut rng = NotRandom::default();
    let (roster, keys) = (&opened.roster, &opened.keys);
    let (seen, secret) = (Seen::default(), keys_of(by));
    Household::write(
        roster,
        keys,
        present,
        id(by),
        secret,
        &seen,
        change,
        &mut rng,
    )
}

/// What `by` makes of what their device opened.
fn try_make(opened: &Opened, by: u8, wanted: &Wanted<'_>, now: i64) -> Result<Submitted, NotMade> {
    let mut rng = other_random(&opened.roster);
    let (roster, keys) = (&opened.roster, &opened.keys);
    Submitted::make(roster, keys, id(by), keys_of(by), wanted, now, &mut rng)
}

/// Other bytes after each change, so that no key is made twice.
fn other_random(roster: &Roster) -> NotRandom {
    let mut rng = NotRandom::default();
    for _ in 0..roster.number() {
        HouseholdKey::first(&mut rng);
    }
    rng
}

impl Stored {
    /// Checks a change as the server does, and stores it with all that came with it.
    fn takes(&mut self, submitted: Submitted) {
        self.roster.accept(&submitted.entry).unwrap();
        self.stores(submitted);
    }

    /// The same for one that is in the list already.
    fn stores(&mut self, submitted: Submitted) {
        assert_eq!(submitted.check(&self.roster, NOW), Ok(()));
        let key = self.roster.key().number;
        let locks = submitted.locks.into_iter();
        self.locks
            .extend(locks.map(|(holder, locked)| (holder, key, locked)));
        self.everything.entries.push(submitted.entry);
        self.everything.older.extend(submitted.older);
        self.everything.records.extend(submitted.record);
    }

    fn makes(&self, by: u8, wanted: &Wanted<'_>) -> Submitted {
        try_make(&self.opens(by), by, wanted, NOW).unwrap()
    }

    fn does(&mut self, by: u8, wanted: &Wanted<'_>) {
        self.takes(self.makes(by, wanted));
    }

    /// What someone makes who has nothing but the list and the link.
    fn joining(&self, invitation: u8, member: u8) -> Submitted {
        let given = self.given_to(invitation);
        let with = link(invitation).receiving();
        let keys = given.open_keys(&self.roster, id(invitation), with).unwrap();
        let (invitation, link) = (id(invitation), link(invitation));
        let wanted = Wanted::Join { invitation, link };
        let mut rng = other_random(&self.roster);
        let (by, secret) = (id(member), keys_of(member));
        Submitted::make(&self.roster, &keys, by, secret, &wanted, NOW, &mut rng).unwrap()
    }

    fn joins(&mut self, invitation: u8, member: u8) {
        self.takes(self.joining(invitation, member));
    }

    /// What the server gives to the device of this member, or for this link.
    fn given_to(&self, holder: u8) -> Everything {
        let own = self.locks.iter().filter(|(of, ..)| *of == id(holder));
        Everything {
            locks: own
                .map(|(_, number, locked)| (*number, locked.clone()))
                .collect(),
            ..self.everything.clone()
        }
    }

    fn opens(&self, member: u8) -> Opened {
        opens(&self.given_to(member), member).unwrap()
    }
}

fn opens(everything: &Everything, member: u8) -> Result<Opened, NotOpened> {
    let first = everything.entries[0].clone();
    let founding = Roster::from_checked(&[first]).unwrap();
    let (anchor, since) = (founding.anchor(), founding.place());
    everything.open(id(member), keys_of(member), &anchor, &since, None)
}

fn name_of(opened: &Opened, member: u8) -> Option<String> {
    let mut members = opened.household.members.iter();
    let member = members.find(|one| one.id == id(member)).unwrap();
    member.profile.as_ref().map(|profile| profile.name.clone())
}

/// What is wrong with the records that are there. Most have none here.
fn wrong(opened: &Opened) -> Vec<(Slot, Unread)> {
    let ignored = opened.household.ignored.iter();
    let there = ignored.filter(|(_, why)| *why != Unread::Missing);
    there.copied().collect()
}

/// A signature of these bytes, which fits nothing.
fn signature(byte: u8) -> Signature {
    Signature::from_slice(&[byte; 3373]).unwrap()
}

/// One of each message, with something in every field, and the bytes that it is
/// sent as, written out by hand.
fn samples() -> (Everything, Vec<u8>, Submitted, Vec<u8>) {
    let entry = |second| SignedEntry {
        entry: vec![1, 2, 3],
        signature: signature(4),
        second,
    };
    // A length of 128 or more takes two bytes: 3373 is 0x0d2d.
    let long = |byte| [&[0xad, 0x1a][..], &[byte; 3373]].concat();
    let one = [&[3, 1, 2, 3][..], &long(4), &[0]].concat();
    let two = [&[3, 1, 2, 3][..], &long(4), &[1], &long(5)].concat();
    let older = Older {
        number: 1,
        sealed_with: 300,
        sealed: vec![6, 7],
    };
    let older_bytes = [1, 0xac, 0x02, 2, 6, 7];
    let record = |slot| SealedRecord {
        slot,
        version: 2,
        key: 3,
        sealed: vec![8],
    };

    let everything = Everything {
        entries: vec![entry(None), entry(Some(signature(5)))],
        locks: vec![(9, vec![10, 11])],
        older: vec![older.clone()],
        records: vec![record(Slot::Household), record(slot_of(SAM))],
    };
    let everything_bytes = [
        &[1, 2][..],
        &one,
        &two,
        &[1, 9, 2, 10, 11],
        &[1],
        &older_bytes,
        &[2, 0, 2, 3, 1, 8],
        &[1],
        &[SAM; 16],
        &[2, 3, 1, 8],
    ]
    .concat();
    let submitted = Submitted {
        entry: entry(None),
        older: vec![older],
        locks: vec![(id(SAM), vec![10, 11])],
        record: Some(record(Slot::Household)),
        forget: true,
    };
    let submitted_bytes = [
        &[1][..],
        &one,
        &[1],
        &older_bytes,
        &[1],
        &[SAM; 16],
        &[2, 10, 11],
        &[1, 0, 2, 3, 1, 8],
        &[1],
    ]
    .concat();
    (everything, everything_bytes, submitted, submitted_bytes)
}

#[test]
fn messages_have_a_form_that_never_changes() {
    let (everything, everything_bytes, submitted, submitted_bytes) = samples();

    assert!(everything.to_bytes() == everything_bytes);
    assert_eq!(Everything::from_bytes(&everything_bytes), Ok(everything));
    assert!(submitted.to_bytes() == submitted_bytes);
    let record = submitted.record.clone().unwrap();
    let mended = Mended {
        older: submitted.older.clone(),
    };
    let mended_bytes = [1, 1, 1, 0xac, 0x02, 2, 6, 7];
    assert_eq!(mended.to_bytes(), mended_bytes);
    assert_eq!(Mended::from_bytes(&mended_bytes), Ok(mended));
    assert_eq!(Submitted::from_bytes(&submitted_bytes), Ok(submitted));
    assert_eq!(record.to_bytes(), [1, 0, 2, 3, 1, 8]);
    assert_eq!(SealedRecord::from_bytes(&[1, 0, 2, 3, 1, 8]), Ok(record));
}

fn text(text: &str) -> Vec<u8> {
    [&[u8::try_from(text.len()).unwrap()], text.as_bytes()].concat()
}

const WORK: Work = Work {
    memory_kib: 65536,
    passes: 3,
    salt: [7; 16],
};
/// How it is sent. 65536 takes three bytes.
const WORK_FIELDS: [u8; 20] = [
    0x80, 0x80, 4, 3, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7,
];
const PROOF: [u8; 32] = [9; 32];

const PASSWORD_LOCK: [u8; 3] = [1, 1, 12];

fn check_code_bytes() -> Vec<u8> {
    [&[1][..], &text("ABCD-EFGH")].concat()
}

fn ask_work_bytes() -> Vec<u8> {
    [&[1][..], &text("léa")].concat()
}

fn work_bytes() -> Vec<u8> {
    [&[1][..], &WORK_FIELDS].concat()
}

fn sign_in_bytes(user_name: &str, device: &str) -> Vec<u8> {
    [&[1][..], &text(user_name), &PROOF, &text(device)].concat()
}

fn signed_in_bytes() -> Vec<u8> {
    [&[1][..], &[HOUSEHOLD; 16], &[SAM; 16], &[2, 10, 11]].concat()
}

fn set_up_bytes() -> Vec<u8> {
    let (.., submitted) = samples();
    [
        &[1][..],
        &text("ABCD-EFGH"),
        &text("sam"),
        &WORK_FIELDS,
        &PROOF,
        &[1, 12],
        &[1, 13],
        // Without its format number, as everything inside another message.
        &submitted[1..],
        &[0, 2, 3, 1, 8],
        &[1],
        &[SAM; 16],
        &[2, 3, 1, 8],
        &text("Firefox, Android"),
    ]
    .concat()
}

#[test]
fn messages_for_signing_in_have_a_form_that_never_changes() {
    let ask = AskWork::from_bytes(&ask_work_bytes()).unwrap();
    assert_eq!(ask.user_name.as_str(), "léa");
    assert_eq!(ask.to_bytes(), ask_work_bytes());

    assert_eq!(Work::from_bytes(&work_bytes()), Ok(WORK));
    assert_eq!(WORK.to_bytes(), work_bytes());

    let bytes = sign_in_bytes("sam", "Firefox, Android");
    let sign_in = SignIn::from_bytes(&bytes).unwrap();
    assert_eq!(sign_in.user_name.as_str(), "sam");
    assert_eq!(sign_in.proof.as_bytes(), &PROOF);
    assert_eq!(sign_in.device.as_str(), "Firefox, Android");
    assert_eq!(sign_in.to_bytes(), bytes);

    let signed_in = SignedIn {
        household: id(HOUSEHOLD),
        member: id(SAM),
        lock: vec![10, 11],
    };
    assert_eq!(signed_in.to_bytes(), signed_in_bytes());
    assert_eq!(SignedIn::from_bytes(&signed_in_bytes()), Ok(signed_in));

    let password_lock = PasswordLock { lock: vec![12] };
    assert_eq!(password_lock.to_bytes(), PASSWORD_LOCK);
    assert_eq!(PasswordLock::from_bytes(&PASSWORD_LOCK), Ok(password_lock));

    let check = CheckCode::from_bytes(&check_code_bytes()).unwrap();
    assert_eq!(check.code, "ABCD-EFGH");
    assert_eq!(check.to_bytes(), check_code_bytes());

    let (_, _, founding, _) = samples();
    let set_up = SetUp::from_bytes(&set_up_bytes()).unwrap();
    assert_eq!(set_up.code, "ABCD-EFGH");
    assert_eq!(set_up.user_name.as_str(), "sam");
    assert_eq!(set_up.work, WORK);
    assert_eq!(set_up.proof.as_bytes(), &PROOF);
    assert_eq!(
        (&set_up.password_lock, &set_up.recovery_lock),
        (&vec![12], &vec![13])
    );
    assert_eq!(set_up.founding, founding);
    assert_eq!(
        (set_up.settings.slot, set_up.profile.slot),
        (Slot::Household, slot_of(SAM))
    );
    assert_eq!(set_up.device.as_str(), "Firefox, Android");
    assert!(set_up.to_bytes() == set_up_bytes());
}

#[test]
fn a_message_for_sign_in_is_never_printed() {
    let sign_in = SignIn::from_bytes(&sign_in_bytes("sam", "Firefox, Android")).unwrap();
    let set_up = SetUp::from_bytes(&set_up_bytes()).unwrap();

    assert_eq!(format!("{:?}", sign_in.proof), "Proof");
    assert_eq!(format!("{sign_in:?}"), "SignIn");
    // It holds the setup code too.
    assert_eq!(format!("{set_up:#?}"), "SetUp");
    let check = CheckCode::from_bytes(&check_code_bytes()).unwrap();
    assert_eq!(format!("{check:?}"), "CheckCode");
}

#[test]
fn a_new_lock_for_a_password_has_the_length_of_one() {
    let check = |length| {
        let lock = vec![1; length];
        PasswordLock { lock }.check()
    };

    assert_eq!(check(173), Ok(()));
    for length in [0, 172, 174, 1169] {
        assert_eq!(check(length), Err(Refused::Broken), "{length}");
    }
}

#[test]
fn a_message_with_a_name_that_nobody_can_have_is_refused() {
    let reads = |user_name, device| SignIn::from_bytes(&sign_in_bytes(user_name, device)).is_ok();
    let longest = "x".repeat(60);

    for device in ["Firefox, Android", "Ein Gerät", "7", &longest] {
        assert!(reads("sam", device), "{device:?}");
        assert_eq!(DeviceName::parse(device).unwrap().as_str(), device);
    }
    let too_long = "x".repeat(61);
    for device in [
        "",
        " ",
        "Fire\nfox",
        "Fire\u{202e}fox",
        "\u{200b}",
        &too_long,
    ] {
        assert!(!reads("sam", device), "{device:?}");
        assert_eq!(DeviceName::parse(device), Err(NotADeviceName), "{device:?}");
    }
    for user_name in ["", "Sam", "sam lee", "..."] {
        assert!(!reads(user_name, "Firefox, Android"), "{user_name:?}");
    }
}

#[test]
fn a_message_is_refused_in_any_other_form() {
    let (_, everything, _, submitted) = samples();
    fn refuses<T: Message>(bytes: &[u8]) {
        let refused = |bytes: &[u8], why| assert_eq!(T::from_bytes(bytes).err(), Some(why));
        refused(&[], Refused::Broken);
        refused(&[&[0][..], &bytes[1..]].concat(), Refused::Broken);
        refused(&[&[2][..], &bytes[1..]].concat(), Refused::TooNew);
        refused(&[2], Refused::TooNew);
        refused(&[bytes, &[0]].concat(), Refused::Broken);
        refused(&bytes[..bytes.len() - 1], Refused::Broken);
    }

    refuses::<Everything>(&everything);
    refuses::<Submitted>(&submitted);
    refuses::<Mended>(&[1, 1, 1, 0xac, 0x02, 2, 6, 7]);
    refuses::<SealedRecord>(&[1, 0, 2, 3, 1, 8]);
    refuses::<AskWork>(&ask_work_bytes());
    refuses::<Work>(&work_bytes());
    refuses::<SignIn>(&sign_in_bytes("sam", "Firefox, Android"));
    refuses::<SignedIn>(&signed_in_bytes());
    refuses::<SetUp>(&set_up_bytes());
    refuses::<PasswordLock>(&PASSWORD_LOCK);
    refuses::<CheckCode>(&check_code_bytes());
    // A number written longer than needed.
    let longer = SealedRecord::from_bytes(&[1, 0, 0x82, 0, 3, 1, 8]);
    assert_eq!(longer, Err(Refused::Broken));
    // More content than there is.
    let endless = [&[1, 0, 2, 3][..], &[0xff; 9], &[1]].concat();
    assert_eq!(SealedRecord::from_bytes(&endless), Err(Refused::Broken));
}

#[test]
fn a_device_puts_together_what_the_server_gives() {
    for member in [ALEX, SAM] {
        let opened = HOME.opens(member);

        assert_eq!(opened.roster, HOME.roster);
        assert_eq!(
            opened.keys.newest().fingerprint(),
            HOME.roster.key().fingerprint
        );
        assert_eq!(name_of(&opened, ALEX).as_deref(), Some("Alex"));
        assert_eq!(wrong(&opened), []);
    }
}

#[test]
fn a_device_takes_no_list_that_is_not_right() {
    let given = HOME.given_to(SAM);
    let refused = |given: &Everything, known, why| {
        let opened = given.open(id(SAM), keys_of(SAM), &anchor(), &founding(), known);
        assert_eq!(opened.unwrap_err(), why);
    };

    let other = Anchor([7; 32]);
    let opened = given.open(id(SAM), keys_of(SAM), &other, &founding(), None);
    assert_eq!(opened.unwrap_err(), NotOpened::List(Refused::Broken));

    let mut false_one = given.clone();
    false_one.entries[1].signature = signature(1);
    refused(&false_one, None, NotOpened::List(Refused::Broken));

    // Without its last change, which this device has seen.
    let mut shorter = given.clone();
    shorter.entries.pop();
    refused(&shorter, Some(&HOME.roster), NotOpened::OtherList);
    assert!(opens(&shorter, SAM).is_ok());

    // A list that goes on is taken.
    let known = opens(&shorter, SAM).unwrap().roster;
    let opened = given.open(id(SAM), keys_of(SAM), &anchor(), &founding(), Some(&known));
    assert_eq!(opened.unwrap().roster, HOME.roster);
}

#[test]
fn a_new_device_is_not_shown_a_list_from_before_a_removal() {
    let before = HOME.given_to(ALEX);
    let mut home = HOME.clone();
    home.does(ALEX, &remove(SAM));
    // What the device that approves the new one knows, in the bundle.
    let since = home.roster.place();
    let open = |given: &Everything| {
        let opened = given.open(id(ALEX), keys_of(ALEX), &anchor(), &since, None);
        opened.map(|opened| opened.roster.number())
    };

    assert_eq!(open(&before), Err(NotOpened::OtherList));
    assert_eq!(open(&home.given_to(ALEX)), Ok(since.number));
}

#[test]
fn a_device_tells_its_member_what_became_of_them() {
    let given = HOME.given_to(SAM);
    for nobody in [KIM, NOBODY] {
        let opened = given.open(id(nobody), keys_of(nobody), &anchor(), &founding(), None);
        assert_eq!(opened.unwrap_err(), NotOpened::NotAMember, "{nobody}");
    }
    let opened = given.open(id(SAM), keys_of(ALEX), &anchor(), &founding(), None);
    assert_eq!(opened.unwrap_err(), NotOpened::OtherKeys);

    let mut home = HOME.clone();
    home.does(ALEX, &remove(SAM));

    let removed = opens(&home.given_to(SAM), SAM);
    assert_eq!(removed.unwrap_err(), NotOpened::NotAMember);
}

#[test]
fn a_device_without_any_lock_that_opens_says_so() {
    let mut given = HOME.given_to(SAM);
    // One that is for someone else, and one that says it is of another key.
    let own = given.locks[0].1.clone();
    given.locks = vec![(2, HOME.given_to(ALEX).locks[1].1.clone()), (1, own)];
    assert_eq!(opens(&given, SAM).unwrap_err(), NotOpened::NoKey);

    given.locks.clear();
    assert_eq!(opens(&given, SAM).unwrap_err(), NotOpened::NoKey);
}

#[test]
fn a_false_lock_beside_the_right_one_does_no_harm() {
    let mut given = HOME.given_to(SAM);
    given.locks.insert(0, (2, vec![1; keys::LOCK]));

    assert!(opens(&given, SAM).is_ok());
}

#[test]
fn a_device_opens_with_the_newest_key_that_it_can_reach() {
    // Sam makes a new household key, and gives it to nobody else.
    let mut home = HOME.clone();
    home.does(ALEX, &role(SAM, Role::Manager));
    home.does(ALEX, &add(NOBODY));
    let mut spoilt = home.makes(SAM, &remove(NOBODY));
    for (holder, locked) in &mut spoilt.locks {
        if *holder != id(SAM) {
            locked.fill(1);
        }
    }
    home.takes(spoilt);
    let written = writes(&home.opens(SAM), Present::None, SAM, name(SAM, "Sam"));
    home.everything.records.push(written.unwrap());

    let opened = home.opens(ALEX);

    assert_eq!(opened.keys.newest().number(), 2);
    assert_eq!(opened.roster.key().number, 3);
    assert!(opened.lacks_present_key);
    assert!(!home.opens(SAM).lacks_present_key);
    assert_eq!(name_of(&opened, ALEX).as_deref(), Some("Alex"));
    assert_eq!(wrong(&opened), [(slot_of(SAM), Unread::MissingKey)]);

    // It is enough to remove Sam, and to go on from there.
    home.does(ALEX, &remove(SAM));
    let opened = home.opens(ALEX);
    assert_eq!(opened.keys.newest().number(), 4);
    assert!(!opened.lacks_present_key);
    assert_eq!(opened.keys.missing(), [3]);
    assert_eq!(name_of(&opened, ALEX).as_deref(), Some("Alex"));
}

#[test]
fn a_key_is_locked_for_who_can_sign_in_and_for_links_that_last() {
    let ids = |now| -> Vec<Id> {
        let holders = holders(&HOME.roster, now);
        holders.into_iter().map(|(id, _)| id).collect()
    };

    assert_eq!(ids(EXPIRES - 1), [id(ALEX), id(SAM), id(OPEN)]);
    assert_eq!(ids(EXPIRES), [id(ALEX), id(SAM)]);
    // Each with the keys that the list has.
    let publics = holders(&HOME.roster, NOW);
    assert_eq!(*publics[1].1, keys_of(SAM).public());
    assert_eq!(*publics[2].1, link(OPEN).public());
}

/// Who gets a lock with this change, in order.
fn locked_for(submitted: &Submitted) -> Vec<Id> {
    let mut holders: Vec<Id> = submitted.locks.iter().map(|(holder, _)| *holder).collect();
    holders.sort_by_key(|holder| *holder.as_bytes());
    holders
}

#[test]
fn a_change_is_made_with_everything_that_it_needs() {
    let joining = |home: &Stored| home.joining(OPEN, NOBODY);
    let by = |by, wanted| move |home: &Stored| home.makes(by, &wanted);
    let forgets = Wanted::Remove {
        of: id(KIM),
        forget: true,
    };
    type Makes<'a> = Box<dyn Fn(&Stored) -> Submitted + 'a>;
    // Who gets a lock, and whose keys are still those of before.
    let (all, both): (&[u8], &[u8]) = (&[ALEX, SAM, OPEN], &[ALEX, SAM]);
    let (one, two) = (&*HOME, &*OF_TWO_MANAGERS);
    let made: [(&Stored, Makes<'_>, &[u8], &[u8]); 10] = [
        (one, Box::new(by(ALEX, add(NOBODY))), &[], both),
        (one, Box::new(by(ALEX, invite(MORE))), &[MORE], both),
        (one, Box::new(by(ALEX, role(SAM, Role::Manager))), &[], both),
        (two, Box::new(by(ALEX, role(SAM, Role::Member))), all, both),
        (one, Box::new(by(ALEX, cancel(OPEN))), both, both),
        (one, Box::new(joining), &[ALEX, SAM, NOBODY], both),
        (one, Box::new(by(ALEX, remove(SAM))), &[ALEX, OPEN], &[ALEX]),
        (one, Box::new(by(ALEX, forgets)), all, both),
        (one, Box::new(by(SAM, renew(SAM))), all, &[ALEX]),
        // The links of a lost device end with it.
        (one, Box::new(by(ALEX, renew(ALEX))), both, &[SAM]),
    ];
    for (number, (before, make, holders, still)) in made.into_iter().enumerate() {
        let submitted = make(before);

        let holders: Vec<Id> = holders.iter().map(|n| id(*n)).collect();
        assert_eq!(locked_for(&submitted), holders, "{number}");
        let change = submitted.entry.read().unwrap().change;
        let adds = matches!(change, RosterChange::Add { .. });
        assert_eq!(submitted.record.is_some(), adds, "{number}");
        assert_eq!(submitted.forget, number == 7);
        let older = submitted.older.iter();
        let older: Vec<_> = older.map(|one| (one.number, one.sealed_with)).collect();
        let brings = holders.len() > 1;
        assert_eq!(older, [(2, 3)][..usize::from(brings)], "{number}");

        // The server takes it, and everyone who is left can go on.
        let mut home = before.clone();
        home.takes(submitted);
        for member in still {
            assert!(!home.opens(*member).lacks_present_key, "{number}");
        }
    }
}

#[test]
fn whoever_comes_in_reads_what_was_there() {
    let mut home = HOME.clone();
    home.joins(OPEN, NOBODY);

    for member in [ALEX, SAM, NOBODY] {
        let opened = home.opens(member);
        assert!(!opened.lacks_present_key);
        assert_eq!(opened.keys.missing(), [0; 0]);
        assert_eq!(name_of(&opened, ALEX).as_deref(), Some("Alex"));
    }
}

/// Sam renews his keys, and seals something false in the place of the key before.
fn with_a_false_link() -> Stored {
    let mut home = HOME.clone();
    let mut spoilt = home.makes(SAM, &renew(SAM));
    spoilt.older[0].sealed.fill(1);
    home.takes(spoilt);
    home
}

/// What someone reads of the name of Alex who got the newest key alone.
fn with_the_newest_alone(home: &Stored, member: u8) -> Option<String> {
    let mut given = home.given_to(member);
    given.locks.drain(..given.locks.len() - 1);
    name_of(&opens(&given, member).unwrap(), ALEX)
}

#[test]
fn a_device_mends_what_someone_sealed_falsely() {
    let mut home = with_a_false_link();
    assert_eq!(with_the_newest_alone(&home, ALEX), None);
    let mut rng = other_random(&home.roster);

    let mended = home.opens(ALEX).mend(&mut rng).unwrap();

    assert_eq!(mended.check(&home.roster), Ok(()));
    let pairs = mended.older.iter();
    let pairs: Vec<_> = pairs.map(|one| (one.number, one.sealed_with)).collect();
    assert_eq!(pairs, [(2, 3)]);
    // The false one is still there, and comes first.
    home.everything.older.extend(mended.older);
    assert_eq!(with_the_newest_alone(&home, ALEX).as_deref(), Some("Alex"));
    assert_eq!(home.opens(ALEX).mend(&mut rng), None);
}

#[test]
fn a_device_mends_only_what_it_can_and_has_to() {
    let mut rng = NotRandom::default();
    assert_eq!(HOME.opens(ALEX).mend(&mut rng), None);

    // The present key is missing here: only a new one helps.
    let mut home = HOME.clone();
    let mut spoilt = home.makes(SAM, &renew(SAM));
    let locks = spoilt.locks.iter_mut();
    locks.for_each(|(_, locked)| locked.fill(1));
    spoilt.older[0].sealed.fill(1);
    home.takes(spoilt);
    assert_eq!(home.opens(ALEX).mend(&mut rng), None);
}

#[test]
fn mended_keys_are_older_ones_sealed_with_the_present_one() {
    // The present key is number 2.
    let mended = |older: Vec<Older>| Mended { older }.check(&HOME.roster);
    assert_eq!(mended(vec![an_older_key(1, 2)]), Ok(()));

    let twice = vec![an_older_key(1, 2); 2];
    let with_a_later_one = vec![an_older_key(1, 3)];
    let itself = vec![an_older_key(2, 2)];
    let zero = vec![an_older_key(0, 2)];
    let mut longer = vec![an_older_key(1, 2)];
    longer[0].sealed.push(0);
    for wrong in [vec![], twice, with_a_later_one, itself, zero, longer] {
        assert_eq!(mended(wrong), Err(Refused::Broken));
    }
    // Another key came meanwhile.
    let home = with_a_false_link();
    let late = Mended {
        older: vec![an_older_key(1, 2)],
    };
    assert_eq!(late.check(&home.roster), Err(Refused::OutOfDate));
}

#[test]
fn at_most_50_older_keys_are_sent_at_once() {
    let sent = |count| {
        let older: Vec<Older> = (1..=count).map(|n| an_older_key(n, 60)).collect();
        check_sealed_with(&older, 60)
    };

    assert_eq!(sent(50), Ok(()));
    assert_eq!(sent(51), Err(Refused::Broken));
}

#[test]
fn who_lacks_the_present_key_makes_a_new_one_before_anything_else() {
    let mut home = HOME.clone();
    let mut spoilt = home.makes(SAM, &renew(SAM));
    spoilt
        .locks
        .iter_mut()
        .for_each(|(_, locked)| locked.fill(1));
    home.takes(spoilt);
    let opened = home.opens(ALEX);
    assert!(opened.lacks_present_key);

    let wrong = NotMade::Record(Rejected::WrongKeys);
    for wanted in [invite(MORE), add(NOBODY)] {
        assert_eq!(try_make(&opened, ALEX, &wanted, NOW), Err(wrong));
    }
    home.does(ALEX, &cancel(OPEN));
    home.does(ALEX, &invite(MORE));
}

#[test]
fn a_change_that_the_rules_refuse_is_not_made() {
    let (alex, sam) = (HOME.opens(ALEX), HOME.opens(SAM));
    let refused = |refusal| NotMade::List(Refused::NotAllowed(refusal));
    let nameless = Wanted::Add {
        member: id(NOBODY),
        profile: Profile { name: " ".into() },
    };

    let made = |opened, by, wanted: &Wanted<'_>| try_make(opened, by, wanted, NOW).unwrap_err();
    assert_eq!(
        made(&sam, SAM, &cancel(OPEN)),
        refused(Refusal::NotAManager)
    );
    assert_eq!(
        made(&alex, ALEX, &remove(ALEX)),
        refused(Refusal::LastManager)
    );
    assert_eq!(
        made(&alex, ALEX, &nameless),
        NotMade::Record(Rejected::BadName)
    );
    // Keys that were opened for another list than this one.
    let mut home = HOME.clone();
    home.does(ALEX, &cancel(OPEN));
    let later = Opened {
        roster: home.roster,
        ..HOME.opens(ALEX)
    };
    let wrong = NotMade::Record(Rejected::WrongKeys);
    assert_eq!(made(&later, ALEX, &remove(SAM)), wrong);
}

/// A record of the right size that nobody could open.
fn record_of(member: u8, version: u32, key: u32) -> SealedRecord {
    SealedRecord {
        slot: slot_of(member),
        version,
        key,
        sealed: vec![0; STEP],
    }
}

/// A change by `by`, and the list with it.
fn submitted(by: u8, wanted: &Wanted<'_>) -> (Submitted, Roster) {
    submitted_in(&HOME, by, wanted)
}

fn submitted_in(home: &Stored, by: u8, wanted: &Wanted<'_>) -> (Submitted, Roster) {
    let submitted = home.makes(by, wanted);
    let mut roster = home.roster.clone();
    roster.accept(&submitted.entry).unwrap();
    (submitted, roster)
}

/// What each check says of this change, once something in it is another.
type Cases<'a> = &'a [(&'a str, Refused, &'a dyn Fn(&mut Submitted))];

/// `right` is taken, and nothing else is.
fn only_takes(right: &Submitted, roster: &Roster, cases: Cases<'_>) {
    assert_eq!(right.check(roster, NOW), Ok(()));
    for (what, why, change) in cases {
        let mut wrong = right.clone();
        change(&mut wrong);
        assert_eq!(wrong.check(roster, NOW), Err(*why), "{what}");
    }
}

fn a_lock(holder: u8) -> (Id, Vec<u8>) {
    (id(holder), vec![0; keys::LOCK])
}

fn an_older_key(number: u32, sealed_with: u32) -> Older {
    Older {
        number,
        sealed_with,
        sealed: vec![0; 73],
    }
}

#[test]
fn a_change_of_role_to_manager_comes_alone() {
    let (right, roster) = submitted(ALEX, &role(SAM, Role::Manager));
    only_takes(
        &right,
        &roster,
        &[
            ("a lock", Refused::Broken, &|s| s.locks.push(a_lock(ALEX))),
            ("an older key", Refused::Broken, &|s| {
                s.older = vec![an_older_key(1, 2)];
            }),
            ("a record", Refused::Broken, &|s| {
                s.record = Some(record_of(SAM, 1, 2));
            }),
            ("forget", Refused::Broken, &|s| s.forget = true),
        ],
    );
}

#[test]
fn a_new_member_comes_with_their_first_record() {
    let (right, roster) = submitted(ALEX, &add(NOBODY));
    only_takes(
        &right,
        &roster,
        &[
            ("none", Refused::Broken, &|s| s.record = None),
            ("of another", Refused::Broken, &|s| {
                s.record = Some(record_of(SAM, 1, 2));
            }),
            ("of the household", Refused::Broken, &|s| {
                s.record.as_mut().unwrap().slot = Slot::Household;
            }),
            ("a size", Refused::Broken, &|s| {
                s.record.as_mut().unwrap().sealed.push(0);
            }),
            ("a version", Refused::OutOfDate, &|s| {
                s.record.as_mut().unwrap().version = 2;
            }),
            ("a key", Refused::OutOfDate, &|s| {
                s.record.as_mut().unwrap().key = 1;
            }),
            ("a lock", Refused::Broken, &|s| s.locks.push(a_lock(NOBODY))),
            ("an older key", Refused::Broken, &|s| {
                s.older = vec![an_older_key(1, 2)];
            }),
            ("forget", Refused::Broken, &|s| s.forget = true),
        ],
    );
}

#[test]
fn an_invitation_comes_with_one_lock() {
    let (right, roster) = submitted(ALEX, &invite(MORE));
    only_takes(
        &right,
        &roster,
        &[
            ("none", Refused::Broken, &|s| s.locks.clear()),
            ("twice", Refused::Broken, &|s| s.locks.push(a_lock(MORE))),
            ("another", Refused::Broken, &|s| {
                s.locks = vec![a_lock(OPEN)]
            }),
            ("one more", Refused::Broken, &|s| s.locks.push(a_lock(OPEN))),
            ("shorter", Refused::Broken, &|s| {
                s.locks[0].1.pop();
            }),
            ("longer", Refused::Broken, &|s| s.locks[0].1.push(0)),
            ("a record", Refused::Broken, &|s| {
                s.record = Some(record_of(KIM, 1, 2));
            }),
            ("an older key", Refused::Broken, &|s| {
                s.older = vec![an_older_key(1, 2)];
            }),
            ("forget", Refused::Broken, &|s| s.forget = true),
        ],
    );
}

#[test]
fn an_invitation_ends_within_7_days_and_an_hour() {
    let (right, roster) = submitted(ALEX, &invite(MORE));

    for (server, expected) in [
        (EXPIRES - INVITATION_TIME - 3601, Err(Refused::WrongTime)),
        (EXPIRES - INVITATION_TIME - 3600, Ok(())),
        (EXPIRES - 1, Ok(())),
        (EXPIRES, Err(Refused::WrongTime)),
    ] {
        assert_eq!(right.check(&roster, server), expected);
    }
}

/// So that a removal always fits into what the server takes at once.
#[test]
fn a_household_has_room_for_200_who_get_its_key() {
    // Alex and Sam, the open link, and more.
    for (more, answer) in [(196, Ok(())), (197, Err(Refused::Full))] {
        let mut opened = HOME.opens(ALEX);
        opened
            .roster
            .fill(more, id(ALEX), &link(OPEN).public(), EXPIRES);
        assert_eq!(holders(&opened.roster, NOW).len(), 3 + usize::from(more));

        let made = try_make(&opened, ALEX, &invite(MORE), NOW);
        assert_eq!(made.map(|_| ()), answer.map_err(NotMade::List));

        // Nor does the server take it from an app that does not ask.
        let (invitation, mut roster) = submitted(ALEX, &invite(MORE));
        roster.fill(more, id(ALEX), &link(OPEN).public(), EXPIRES);
        assert_eq!(invitation.check(&roster, NOW), answer);
        // Those that have expired take no place.
        roster.fill(more, id(ALEX), &link(OPEN).public(), NOW);
        assert_eq!(invitation.check(&roster, NOW), answer);
    }
}

/// What can be wrong with a change that brings key 3. The first lock is that of a
/// member, and the last one that of the open invitation.
const WITH_A_KEY: Cases<'static> = &[
    ("no older key", Refused::Broken, &|s| s.older.clear()),
    ("one older key twice", Refused::Broken, &|s| {
        s.older.push(s.older[0].clone());
    }),
    ("a false one beside it", Refused::Broken, &|s| {
        s.older.push(an_older_key(3, 3));
    }),
    ("one of before beside it", Refused::Broken, &|s| {
        s.older.push(an_older_key(1, 2));
    }),
    ("older key 0", Refused::Broken, &|s| {
        s.older = vec![an_older_key(0, 3)];
    }),
    ("the new key", Refused::Broken, &|s| {
        s.older = vec![an_older_key(3, 3)];
    }),
    ("sealed with another", Refused::Broken, &|s| {
        s.older = vec![an_older_key(2, 4)];
    }),
    ("sealed with an old one", Refused::Broken, &|s| {
        s.older = vec![an_older_key(1, 2)];
    }),
    ("a longer older key", Refused::Broken, &|s| {
        s.older[0].sealed.push(0);
    }),
    ("a shorter older key", Refused::Broken, &|s| {
        s.older[0].sealed.pop();
    }),
    ("no locks", Refused::Broken, &|s| s.locks.clear()),
    ("one lock missing", Refused::Broken, &|s| {
        s.locks.remove(0);
    }),
    ("one twice", Refused::Broken, &|s| {
        s.locks.push(s.locks[0].clone());
    }),
    ("one twice for another", Refused::Broken, &|s| {
        s.locks[1] = s.locks[0].clone();
    }),
    ("for someone without a login", Refused::Broken, &|s| {
        s.locks.push(a_lock(KIM));
    }),
    ("for nobody", Refused::Broken, &|s| {
        s.locks.push(a_lock(NOBODY + 1));
    }),
    ("for a used link", Refused::Broken, &|s| {
        s.locks.push(a_lock(USED));
    }),
    ("a longer lock", Refused::Broken, &|s| s.locks[0].1.push(0)),
    ("a record", Refused::Broken, &|s| {
        s.record = Some(record_of(ALEX, 2, 3));
    }),
];
const FORGET: Cases<'static> = &[("forget", Refused::Broken, &|s| s.forget = true)];

#[test]
fn a_removal_comes_with_the_new_key_for_everyone_else() {
    let (mut right, roster) = submitted(ALEX, &remove(SAM));
    only_takes(&right, &roster, WITH_A_KEY);
    let for_sam: Cases<'_> = &[("for the removed", Refused::Broken, &|s| {
        s.locks.push(a_lock(SAM));
    })];
    only_takes(&right, &roster, for_sam);
    // As many older keys as the author says that it takes.
    right.older.push(an_older_key(1, 3));
    only_takes(&right, &roster, &[]);

    right.forget = true;
    assert_eq!(right.check(&roster, NOW), Ok(()));
}

#[test]
fn whatever_else_brings_a_key_comes_with_as_much() {
    let joined = HOME.joining(OPEN, NOBODY);
    let mut with_nobody = HOME.roster.clone();
    with_nobody.accept(&joined.entry).unwrap();

    let others = [
        (&*HOME, cancel(OPEN)),
        (&*HOME, renew(ALEX)),
        (&*OF_TWO_MANAGERS, role(SAM, Role::Member)),
    ];
    let others = others.map(|(home, wanted)| submitted_in(home, ALEX, &wanted));
    for (right, roster) in others.iter().chain([&(joined, with_nobody)]) {
        only_takes(right, roster, WITH_A_KEY);
        only_takes(right, roster, FORGET);
    }
}

/// The clocks of the device and of the server differ a little.
#[test]
fn a_link_that_is_about_to_end_may_be_left_out() {
    let (right, roster) = submitted(ALEX, &remove(SAM));
    let mut without = right.clone();
    without.locks.retain(|(holder, _)| *holder == id(ALEX));
    assert_eq!(without.locks.len() + 1, right.locks.len());

    for (now, expected) in [
        (NOW, Err(Refused::WrongTime)),
        (EXPIRES - 3601, Err(Refused::WrongTime)),
        (EXPIRES - 3600, Ok(())),
        (EXPIRES + 3600, Ok(())),
    ] {
        assert_eq!(without.check(&roster, now), expected);
        // With its lock it is right at any time.
        assert_eq!(right.check(&roster, now), Ok(()));
    }
}

#[test]
fn an_expired_link_lets_nobody_in() {
    let joining = HOME.joining(OPEN, NOBODY);
    let mut roster = HOME.roster.clone();
    roster.accept(&joining.entry).unwrap();

    assert_eq!(joining.check(&roster, EXPIRES - 1), Ok(()));
    let refused = Err(Refused::NotAllowed(Refusal::NotAMember));
    assert_eq!(joining.check(&roster, EXPIRES), refused);
}

#[test]
fn a_founding_comes_with_one_lock_and_no_older_key() {
    let mut rng = NotRandom::default();
    let founded = Submitted::found(id(HOUSEHOLD), id(ALEX), keys_of(ALEX), &mut rng);
    let (roster, _, right) = founded.unwrap();
    only_takes(
        &right,
        &roster,
        &[
            ("no lock", Refused::Broken, &|s| s.locks.clear()),
            ("a lock too many", Refused::Broken, &|s| {
                s.locks.push(a_lock(SAM));
            }),
            ("an older key", Refused::Broken, &|s| {
                s.older = vec![an_older_key(1, 1)];
            }),
            ("older key 0", Refused::Broken, &|s| {
                s.older = vec![an_older_key(0, 1)];
            }),
        ],
    );
}

#[test]
fn a_record_follows_the_one_before_it() {
    let follows = |present, version, key| {
        let record = record_of(SAM, version, key);
        record.check_follows(present, &HOME.roster)
    };

    assert_eq!(follows(None, 1, 2), Ok(()));
    assert_eq!(follows(Some(1), 2, 2), Ok(()));
    for (present, version, key) in [
        (None, 0, 2),
        (None, 2, 2),
        (Some(1), 1, 2),
        (Some(1), 3, 2),
        (Some(1), u32::MAX, 2),
        (Some(u32::MAX), 0, 2),
        (Some(u32::MAX), u32::MAX, 2),
        (None, 1, 0),
        (None, 1, 1),
        (None, 1, 3),
    ] {
        let refused = Err(Refused::OutOfDate);
        assert_eq!(follows(present, version, key), refused, "{version} {key}");
    }
    let mut longer = record_of(SAM, 1, 2);
    longer.sealed.push(0);
    let refused = longer.check_follows(None, &HOME.roster);
    assert_eq!(refused, Err(Refused::Broken));
}
