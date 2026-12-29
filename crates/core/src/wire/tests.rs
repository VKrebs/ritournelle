//! The tests of `wire`.

use std::sync::LazyLock;

use super::*;
use crate::Role;
use crate::crypto::Signature;
use crate::crypto::test_random::NotRandom;
use crate::household::{Change, Present};
use crate::keys::LinkSecret;
use crate::record::tests::{ALEX, KIM, NOBODY, SAM, id, keys_of, name, slot_of};
use crate::record::{STEP, Unread};

const HOUSEHOLD: u8 = 100;
/// Invitations: one that is used, and one that stays open.
const USED: u8 = 21;
const OPEN: u8 = 22;
const EXPIRES: i64 = 1000;

static LINKS: LazyLock<Vec<LinkSecret>> = LazyLock::new(|| {
    let secrets = [USED, OPEN].map(|n| LinkSecret::from_slice(&[n; 32]).unwrap());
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

/// Alex, who is the manager and has a name, Kim without a login, Sam, and an open
/// invitation.
static HOME: LazyLock<Stored> = LazyLock::new(|| {
    let mut rng = NotRandom::default();
    let key = HouseholdKey::first(&mut rng);
    let founded = Roster::found(id(HOUSEHOLD), id(ALEX), keys_of(ALEX), &key);
    let (roster, first) = founded.unwrap();
    let mut home = Stored {
        everything: Everything {
            entries: vec![first],
            locks: Vec::new(),
            older: Vec::new(),
            records: Vec::new(),
            invitations: vec![(id(OPEN), EXPIRES)],
        },
        locks: Vec::new(),
        roster,
    };
    home.locks(&key, ALEX, &keys_of(ALEX).public());
    home.lists(ALEX, RosterChange::Add { member: id(KIM) }, None);
    home.lists(ALEX, invite(USED), None);
    let joined = home
        .roster
        .join(id(USED), id(SAM), keys_of(SAM), link(USED));
    home.takes(joined.unwrap());
    home.locks(&key, SAM, &keys_of(SAM).public());
    home.lists(ALEX, invite(OPEN), None);
    home.locks(&key, OPEN, &link(OPEN).public());
    let opened = home.opens(ALEX);
    let named = writes(&opened, Present::None, ALEX, name(ALEX, "Alex"));
    home.everything.records.push(named.unwrap());
    home
});

fn invite(invitation: u8) -> RosterChange {
    RosterChange::Invite {
        invitation: id(invitation),
        to: None,
        public: link(invitation).public(),
    }
}

fn anchor() -> Anchor {
    HOME.roster.anchor()
}

fn writes(
    opened: &Opened,
    present: Present<'_>,
    by: u8,
    change: Change,
) -> Result<SealedRecord, crate::Rejected> {
    let mut rng = NotRandom::default();
    let (roster, keys) = (&opened.roster, &opened.keys);
    Household::write(roster, keys, present, id(by), keys_of(by), change, &mut rng)
}

impl Stored {
    fn takes(&mut self, entry: SignedEntry) {
        self.roster.accept(&entry).unwrap();
        self.everything.entries.push(entry);
    }

    fn lists(&mut self, by: u8, change: RosterChange, key: Option<&HouseholdKey>) {
        let entry = self.roster.write(id(by), change, key, keys_of(by));
        self.takes(entry.unwrap());
    }

    fn locks(&mut self, key: &HouseholdKey, holder: u8, public: &Public) {
        let mut rng = NotRandom::default();
        let locked = key.lock_for(id(HOUSEHOLD), id(holder), public, &mut rng);
        self.locks.push((id(holder), key.number(), locked.unwrap()));
    }

    /// What the server gives to the device of this member.
    fn given_to(&self, member: u8) -> Everything {
        let own = self
            .locks
            .iter()
            .filter(|(holder, ..)| *holder == id(member));
        Everything {
            locks: own
                .map(|(_, number, locked)| (*number, locked.clone()))
                .collect(),
            ..self.everything.clone()
        }
    }

    fn opens(&self, member: u8) -> Opened {
        let anchor = self.roster.anchor();
        let given = self.given_to(member);
        given
            .open(id(member), keys_of(member), &anchor, None)
            .unwrap()
    }

    /// A new household key by `by`, locked for these members alone.
    fn changes_key(&mut self, by: u8, change: RosterChange, lock_to: &[u8]) -> HouseholdKey {
        let mut rng = NotRandom::default();
        // Other bytes than those of the keys before.
        for _ in self.roster.notices() {
            HouseholdKey::first(&mut rng);
        }
        let opened = self.opens(by);
        let (next, older) = opened.keys.next(id(HOUSEHOLD), &mut rng).unwrap();
        self.lists(by, change, Some(&next));
        self.everything.older.extend(older);
        for holder in lock_to {
            self.locks(&next, *holder, &keys_of(*holder).public());
        }
        next
    }
}

fn opens(everything: &Everything, member: u8) -> Result<Opened, NotOpened> {
    everything.open(id(member), keys_of(member), &anchor(), None)
}

fn name_of(opened: &Opened, member: u8) -> Option<String> {
    let mut members = opened.household.members.iter();
    let member = members.find(|one| one.id == id(member)).unwrap();
    member.profile.as_ref().map(|profile| profile.name.clone())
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
        invitations: vec![(id(OPEN), 1000)],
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
        &[1],
        &[OPEN; 16],
        // 1000, doubled as it could be below zero.
        &[0xd0, 0x0f],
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
    assert_eq!(Submitted::from_bytes(&submitted_bytes), Ok(submitted));
    assert_eq!(record.to_bytes(), [1, 0, 2, 3, 1, 8]);
    assert_eq!(SealedRecord::from_bytes(&[1, 0, 2, 3, 1, 8]), Ok(record));
}

#[test]
fn a_message_is_refused_in_any_other_form() {
    let (_, everything, _, submitted) = samples();
    fn refuses<T: Message + std::fmt::Debug + PartialEq>(bytes: &[u8]) {
        let refused = |bytes: &[u8], why| assert_eq!(T::from_bytes(bytes), Err(why));
        refused(&[], Refused::Broken);
        refused(&[&[0][..], &bytes[1..]].concat(), Refused::Broken);
        refused(&[&[2][..], &bytes[1..]].concat(), Refused::TooNew);
        refused(&[2], Refused::TooNew);
        refused(&[bytes, &[0]].concat(), Refused::Broken);
        refused(&bytes[..bytes.len() - 1], Refused::Broken);
    }

    refuses::<Everything>(&everything);
    refuses::<Submitted>(&submitted);
    refuses::<SealedRecord>(&[1, 0, 2, 3, 1, 8]);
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
        assert_eq!(opened.household.ignored, []);
    }
}

#[test]
fn a_device_takes_no_list_that_is_not_right() {
    let given = HOME.given_to(SAM);
    let refused = |given: &Everything, known, why| {
        let opened = given.open(id(SAM), keys_of(SAM), &anchor(), known);
        assert_eq!(opened.unwrap_err(), why);
    };

    let other = Anchor([7; 32]);
    let opened = given.open(id(SAM), keys_of(SAM), &other, None);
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
    let opened = given.open(id(SAM), keys_of(SAM), &anchor(), Some(&known));
    assert_eq!(opened.unwrap().roster, HOME.roster);
}

#[test]
fn a_device_tells_its_member_what_became_of_them() {
    let given = HOME.given_to(SAM);
    for nobody in [KIM, NOBODY] {
        let opened = given.open(id(nobody), keys_of(nobody), &anchor(), None);
        assert_eq!(opened.unwrap_err(), NotOpened::NotAMember, "{nobody}");
    }
    let opened = given.open(id(SAM), keys_of(ALEX), &anchor(), None);
    assert_eq!(opened.unwrap_err(), NotOpened::OtherKeys);

    let mut home = HOME.clone();
    home.changes_key(ALEX, RosterChange::Remove { of: id(SAM) }, &[ALEX]);

    let removed = opens(&home.given_to(SAM), SAM);
    assert_eq!(removed.unwrap_err(), NotOpened::NotAMember);
}

#[test]
fn a_device_without_any_lock_that_opens_says_so() {
    let mut given = HOME.given_to(SAM);
    // One that is for someone else, and one that says it is of another key.
    let own = given.locks[0].1.clone();
    given.locks = vec![(1, HOME.given_to(ALEX).locks[0].1.clone()), (2, own)];
    assert_eq!(opens(&given, SAM).unwrap_err(), NotOpened::NoKey);

    given.locks.clear();
    assert_eq!(opens(&given, SAM).unwrap_err(), NotOpened::NoKey);
}

#[test]
fn a_false_lock_beside_the_right_one_does_no_harm() {
    let mut given = HOME.given_to(SAM);
    given.locks.insert(0, (1, vec![1; keys::LOCK]));

    assert!(opens(&given, SAM).is_ok());
}

#[test]
fn a_device_opens_with_the_newest_key_that_it_can_reach() {
    // Sam makes a new household key, and gives it to nobody else.
    let mut home = HOME.clone();
    let renewed = RosterChange::ChangeRole {
        of: id(SAM),
        to: Role::Manager,
    };
    home.lists(ALEX, renewed, None);
    home.lists(ALEX, RosterChange::Add { member: id(NOBODY) }, None);
    let sams = home.changes_key(SAM, RosterChange::Remove { of: id(NOBODY) }, &[SAM]);
    home.locks
        .push((id(ALEX), sams.number(), vec![1; keys::LOCK]));
    let written = writes(&home.opens(SAM), Present::None, SAM, name(SAM, "Sam"));
    home.everything.records.push(written.unwrap());

    let opened = home.opens(ALEX);

    assert_eq!((opened.keys.newest().number(), sams.number()), (1, 2));
    assert!(opened.lacks_present_key);
    assert!(!home.opens(SAM).lacks_present_key);
    assert_eq!(opened.roster.key().number, 2);
    assert_eq!(name_of(&opened, ALEX).as_deref(), Some("Alex"));
    let ignored = [(slot_of(SAM), Unread::MissingKey)];
    assert_eq!(opened.household.ignored, ignored);

    // It is enough to remove Sam, and to go on from there.
    home.changes_key(ALEX, RosterChange::Remove { of: id(SAM) }, &[ALEX]);
    let opened = home.opens(ALEX);
    assert_eq!(opened.keys.newest().number(), 3);
    assert!(!opened.lacks_present_key);
    assert_eq!(opened.keys.missing(), [2]);
    assert_eq!(name_of(&opened, ALEX).as_deref(), Some("Alex"));
}

#[test]
fn a_key_is_locked_for_who_can_sign_in_and_for_links_that_are_left() {
    let ids = |kept: &[(Id, i64)]| -> Vec<Id> {
        let holders = holders(&HOME.roster, kept);
        holders.into_iter().map(|(id, _)| id).collect()
    };

    let kept = HOME.everything.invitations.as_slice();
    assert_eq!(ids(kept), [id(ALEX), id(SAM), id(OPEN)]);
    assert_eq!(ids(&[]), [id(ALEX), id(SAM)]);
    // The server cannot add one that is not in the list, or is closed there.
    let more = [(id(USED), EXPIRES), (id(NOBODY), EXPIRES)];
    assert_eq!(ids(&more), [id(ALEX), id(SAM)]);
    // Each with the keys that the list has.
    let publics = holders(&HOME.roster, kept);
    assert_eq!(*publics[1].1, keys_of(SAM).public());
    assert_eq!(*publics[2].1, link(OPEN).public());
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

/// A change that `by` could send, with nothing beside it, and the list with it.
fn submitted(by: u8, change: RosterChange) -> (Submitted, Roster) {
    let mut rng = NotRandom::default();
    HouseholdKey::first(&mut rng);
    let roster = &HOME.roster;
    let opened = HOME.opens(by);
    let (next, _) = opened.keys.next(id(HOUSEHOLD), &mut rng).unwrap();
    let entry = match change {
        RosterChange::RenewKeys { .. } => {
            roster.renew(id(by), &next, keys_of(by), keys_of(by + 10))
        }
        RosterChange::Remove { .. } => roster.write(id(by), change, Some(&next), keys_of(by)),
        _ => roster.write(id(by), change, None, keys_of(by)),
    };
    let entry = entry.unwrap();
    let mut roster = roster.clone();
    roster.accept(&entry).unwrap();
    let submitted = Submitted {
        entry,
        older: Vec::new(),
        locks: Vec::new(),
        record: None,
        forget: false,
    };
    (submitted, roster)
}

/// What each check says of this change, once something in it is another.
type Cases<'a> = &'a [(&'a str, Refused, &'a dyn Fn(&mut Submitted))];

/// `right` is taken, and nothing else is.
fn only_takes(right: &Submitted, roster: &Roster, kept: &[(Id, i64)], cases: Cases<'_>) {
    assert_eq!(right.check(roster, kept), Ok(()));
    for (what, why, change) in cases {
        let mut wrong = right.clone();
        change(&mut wrong);
        assert_eq!(wrong.check(roster, kept), Err(*why), "{what}");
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
fn most_changes_come_alone() {
    let role = RosterChange::ChangeRole {
        of: id(SAM),
        to: Role::Manager,
    };
    let cancel = RosterChange::CancelInvitation {
        invitation: id(OPEN),
    };
    for change in [role, cancel] {
        let (right, roster) = submitted(ALEX, change);
        only_takes(
            &right,
            &roster,
            &HOME.everything.invitations,
            &[
                ("a lock", Refused::Broken, &|s| s.locks.push(a_lock(ALEX))),
                ("an older key", Refused::Broken, &|s| {
                    s.older = vec![an_older_key(1, 2)];
                }),
                ("a record", Refused::Broken, &|s| {
                    s.record = Some(record_of(SAM, 1, 1));
                }),
                ("forget", Refused::Broken, &|s| s.forget = true),
            ],
        );
    }
}

#[test]
fn a_new_member_comes_with_their_first_record() {
    let (mut right, roster) = submitted(ALEX, RosterChange::Add { member: id(NOBODY) });
    right.record = Some(record_of(NOBODY, 1, 1));
    only_takes(
        &right,
        &roster,
        &HOME.everything.invitations,
        &[
            ("none", Refused::Broken, &|s| s.record = None),
            ("of another", Refused::Broken, &|s| {
                s.record = Some(record_of(SAM, 1, 1));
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
                s.record.as_mut().unwrap().key = 2;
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
    let third = LinkSecret::from_slice(&[23; 32]).unwrap();
    let change = RosterChange::Invite {
        invitation: id(23),
        to: Some(id(KIM)),
        public: third.public(),
    };
    let (mut right, roster) = submitted(ALEX, change);
    right.locks = vec![a_lock(23)];
    only_takes(
        &right,
        &roster,
        &HOME.everything.invitations,
        &[
            ("none", Refused::Broken, &|s| s.locks.clear()),
            ("twice", Refused::Broken, &|s| s.locks.push(a_lock(23))),
            ("another", Refused::Broken, &|s| {
                s.locks = vec![a_lock(OPEN)]
            }),
            ("one more", Refused::Broken, &|s| s.locks.push(a_lock(OPEN))),
            ("shorter", Refused::Broken, &|s| {
                s.locks[0].1.pop();
            }),
            ("longer", Refused::Broken, &|s| s.locks[0].1.push(0)),
            ("a record", Refused::Broken, &|s| {
                s.record = Some(record_of(KIM, 1, 1));
            }),
            ("an older key", Refused::Broken, &|s| {
                s.older = vec![an_older_key(1, 2)];
            }),
            ("forget", Refused::Broken, &|s| s.forget = true),
        ],
    );
}

/// What can be wrong with a change that brings a new key for Alex and the open
/// invitation.
const WITH_A_KEY: Cases<'static> = &[
    ("no older key", Refused::Broken, &|s| s.older.clear()),
    ("one older key twice", Refused::Broken, &|s| {
        s.older.push(s.older[0].clone());
    }),
    ("a false one beside it", Refused::Broken, &|s| {
        s.older.push(an_older_key(2, 2));
    }),
    ("older key 0", Refused::Broken, &|s| {
        s.older = vec![an_older_key(0, 2)];
    }),
    ("the new key", Refused::Broken, &|s| {
        s.older = vec![an_older_key(2, 2)];
    }),
    ("sealed with another", Refused::Broken, &|s| {
        s.older = vec![an_older_key(1, 3)];
    }),
    ("sealed with an old one", Refused::Broken, &|s| {
        s.older = vec![an_older_key(1, 1)];
    }),
    ("a longer older key", Refused::Broken, &|s| {
        s.older[0].sealed.push(0);
    }),
    ("a shorter older key", Refused::Broken, &|s| {
        s.older[0].sealed.pop();
    }),
    ("no locks", Refused::Broken, &|s| s.locks.clear()),
    ("one lock missing", Refused::Broken, &|s| {
        s.locks.pop();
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
        s.locks.push(a_lock(NOBODY));
    }),
    ("for a used link", Refused::Broken, &|s| {
        s.locks.push(a_lock(USED));
    }),
    ("a longer lock", Refused::Broken, &|s| s.locks[0].1.push(0)),
    ("a record", Refused::Broken, &|s| {
        s.record = Some(record_of(ALEX, 2, 2));
    }),
];

#[test]
fn a_removal_comes_with_the_new_key_for_everyone_else() {
    let (mut right, roster) = submitted(ALEX, RosterChange::Remove { of: id(SAM) });
    right.older = vec![an_older_key(1, 2)];
    right.locks = vec![a_lock(OPEN), a_lock(ALEX)];
    let kept = &HOME.everything.invitations;
    only_takes(&right, &roster, kept, WITH_A_KEY);
    let for_sam: Cases<'_> = &[("for the removed", Refused::Broken, &|s| {
        s.locks.push(a_lock(SAM));
    })];
    only_takes(&right, &roster, kept, for_sam);

    right.forget = true;
    assert_eq!(right.check(&roster, kept), Ok(()));
}

#[test]
fn new_keys_come_with_a_new_household_key() {
    let public = keys_of(SAM + 10).public();
    let (mut right, roster) = submitted(SAM, RosterChange::RenewKeys { public });
    right.older = vec![an_older_key(1, 2)];
    right.locks = vec![a_lock(SAM), a_lock(ALEX), a_lock(OPEN)];
    let kept = &HOME.everything.invitations;

    only_takes(&right, &roster, kept, WITH_A_KEY);
    let forget: Cases<'_> = &[("forget", Refused::Broken, &|s| s.forget = true)];
    only_takes(&right, &roster, kept, forget);
}

#[test]
fn a_change_seals_several_older_keys_if_it_has_to() {
    let mut home = HOME.clone();
    home.changes_key(ALEX, RosterChange::Remove { of: id(KIM) }, &[ALEX, SAM]);
    let mut rng = NotRandom::default();
    HouseholdKey::first(&mut rng);
    HouseholdKey::first(&mut rng);
    let next = home.opens(ALEX).keys.next(id(HOUSEHOLD), &mut rng);
    let change = RosterChange::Remove { of: id(SAM) };
    home.lists(ALEX, change, Some(&next.unwrap().0));
    let right = Submitted {
        entry: home.everything.entries.pop().unwrap(),
        older: vec![an_older_key(2, 3), an_older_key(1, 3)],
        locks: vec![a_lock(ALEX), a_lock(OPEN)],
        record: None,
        forget: false,
    };
    let cases: Cases<'_> = &[("one that is sealed with another", Refused::Broken, &|s| {
        s.older[1].sealed_with = 2;
    })];

    only_takes(&right, &home.roster, &HOME.everything.invitations, cases);
}

#[test]
fn a_lock_for_a_link_that_just_expired_asks_to_look_again() {
    let (mut right, roster) = submitted(ALEX, RosterChange::Remove { of: id(SAM) });
    right.older = vec![an_older_key(1, 2)];
    right.locks = vec![a_lock(ALEX)];
    let expired: Cases<'_> = &[("expired", Refused::OutOfDate, &|s| {
        s.locks.push(a_lock(OPEN));
    })];

    only_takes(&right, &roster, &[], expired);
}

#[test]
fn founding_and_joining_are_no_changes_to_submit() {
    let given = &HOME.everything;
    for entry in [&given.entries[0], &given.entries[3]] {
        let submitted = Submitted {
            entry: entry.clone(),
            older: Vec::new(),
            locks: Vec::new(),
            record: None,
            forget: false,
        };
        let checked = submitted.check(&HOME.roster, &given.invitations);
        assert_eq!(checked, Err(Refused::Broken));
    }
}

#[test]
fn a_record_follows_the_one_before_it() {
    let follows = |present, version, key| {
        let record = record_of(SAM, version, key);
        record.check_follows(present, &HOME.roster)
    };

    assert_eq!(follows(None, 1, 1), Ok(()));
    assert_eq!(follows(Some(1), 2, 1), Ok(()));
    for (present, version, key) in [
        (None, 0, 1),
        (None, 2, 1),
        (Some(1), 1, 1),
        (Some(1), 3, 1),
        (Some(1), u32::MAX, 1),
        (Some(u32::MAX), 0, 1),
        (Some(u32::MAX), u32::MAX, 1),
        (None, 1, 0),
        (None, 1, 2),
    ] {
        let refused = Err(Refused::OutOfDate);
        assert_eq!(follows(present, version, key), refused, "{version} {key}");
    }
    let mut longer = record_of(SAM, 1, 1);
    longer.sealed.push(0);
    let refused = longer.check_follows(None, &HOME.roster);
    assert_eq!(refused, Err(Refused::Broken));
}
