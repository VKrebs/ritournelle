//! The tests of `record`, and a household that those of `household` use too.

use std::sync::LazyLock;

use rand_core::Rng;

use super::*;
use crate::Role;
use crate::crypto::test_random::NotRandom;
use crate::crypto::{Unreadable, sealed_length};
use crate::household::{Change, Household, Member};
use crate::keys::{KeyNotice, LinkSecret, Older};
use crate::roster::RosterChange;

const HOUSEHOLD: u8 = 100;
/// The founder and manager.
pub(crate) const ALEX: u8 = 1;
/// A member with a login.
pub(crate) const SAM: u8 = 2;
/// Added by name, without a login.
pub(crate) const KIM: u8 = 3;
pub(crate) const NOBODY: u8 = 9;
const INVITATION: u8 = 21;

pub(crate) fn id(n: u8) -> Id {
    Id::from_bytes([n; 16])
}

pub(crate) fn slot_of(n: u8) -> Slot {
    Slot::Member(id(n))
}

// Keys take most of the time, so they are made once for all tests.
static MEMBERS: LazyLock<Vec<MemberSecret>> = LazyLock::new(|| {
    let secrets = (0..20).map(|n| MemberSecret::from_slice(&[n; 32]).unwrap());
    secrets.collect()
});

/// The keys of member `n`. Those that they renew to are at `n + 10`.
pub(crate) fn keys_of(n: u8) -> &'static MemberSecret {
    &MEMBERS[usize::from(n)]
}

/// The key rings whose newest key has number 1, 2 and so on.
static RINGS: LazyLock<Vec<KeyRing>> = LazyLock::new(|| (1..=4).map(make_ring).collect());

fn make_ring(newest: u32) -> KeyRing {
    // The same randomness each time, so the same keys.
    let mut rng = NotRandom::default();
    let mut key = HouseholdKey::first(&mut rng);
    let mut older: Vec<Older> = Vec::new();
    let mut notices = vec![notice(&key)];
    while key.number() < newest {
        let (next, before) = key.after(id(HOUSEHOLD), &notice(&key), &mut rng).unwrap();
        notices.push(notice(&next));
        older.push(before);
        key = next;
    }
    KeyRing::open(id(HOUSEHOLD), key, &older, &notices).unwrap()
}

fn notice(key: &HouseholdKey) -> KeyNotice {
    KeyNotice {
        number: key.number(),
        fingerprint: key.fingerprint(),
    }
}

fn ring(newest: u32) -> &'static KeyRing {
    &RINGS[usize::try_from(newest).unwrap() - 1]
}

pub(crate) fn name(of: u8, name: &str) -> Change {
    let name = name.to_owned();
    Change::Profile {
        of: id(of),
        profile: Profile { name },
    }
}

fn away(of: u8, away: bool) -> Change {
    Change::Away { of: id(of), away }
}

fn time_zone(name: &str) -> Change {
    Change::TimeZone(name.to_owned())
}

/// A present member with a login.
pub(crate) fn person(n: u8, name: Option<&str>, role: Role) -> Member {
    Member {
        id: id(n),
        role,
        login: true,
        away: false,
        present: true,
        profile: name.map(|name| Profile {
            name: name.to_owned(),
        }),
    }
}

/// A list of members and the records beside it, as a device receives them.
#[derive(Clone)]
pub(crate) struct Home {
    pub roster: Roster,
    pub records: Vec<SealedRecord>,
}

static OF_THREE: LazyLock<Home> = LazyLock::new(|| {
    let first = ring(1).newest();
    let founded = Roster::found(id(HOUSEHOLD), id(ALEX), keys_of(ALEX), first);
    let (roster, _) = founded.unwrap();
    let mut home = Home {
        roster,
        records: Vec::new(),
    };
    home.lists(ALEX, RosterChange::Add { member: id(KIM) });
    home.joins(SAM, None);
    home
});

static WITH_NAMES: LazyLock<Home> = LazyLock::new(|| {
    let mut home = Home::of_three();
    home.makes(ALEX, time_zone("Europe/Paris"));
    home.makes(ALEX, name(ALEX, "Alex"));
    home.makes(ALEX, name(KIM, "Kim"));
    home.makes(SAM, name(SAM, "Sam"));
    home
});

impl Home {
    /// Alex, who is the manager, Kim without a login, and Sam. The list has 4
    /// entries, and there are no records.
    pub fn of_three() -> Self {
        OF_THREE.clone()
    }

    /// The same with a name for each, and a time zone.
    pub fn with_names() -> Self {
        WITH_NAMES.clone()
    }

    /// Changes the list.
    pub fn lists(&mut self, by: u8, change: RosterChange) {
        let removes = matches!(change, RosterChange::Remove { .. });
        let key = removes.then(|| ring(self.key() + 1).newest());
        let written = self.roster.write(id(by), change, key, keys_of(by));
        self.roster.accept(&written.unwrap()).unwrap();
    }

    /// Lets `member` in with a link: someone new, or `to`.
    fn joins(&mut self, member: u8, to: Option<u8>) {
        // Each link and its secret are used once.
        let number = INVITATION + u8::try_from(self.roster.number()).unwrap();
        let link = LinkSecret::from_slice(&[number; 32]).unwrap();
        self.lists(
            ALEX,
            RosterChange::Invite {
                invitation: id(number),
                to: to.map(id),
                public: link.public(),
            },
        );
        let secret = keys_of(member);
        let joined = self.roster.join(id(number), id(member), secret, &link);
        self.roster.accept(&joined.unwrap()).unwrap();
    }

    pub fn renews(&mut self, by: u8) {
        let key = ring(self.key() + 1).newest();
        let (present, new) = (keys_of(by), keys_of(by + 10));
        let renewed = self.roster.renew(id(by), key, present, new);
        self.roster.accept(&renewed.unwrap()).unwrap();
    }

    /// The number of the present household key.
    fn key(&self) -> u32 {
        self.roster.key().number
    }

    pub fn record(&self, slot: Slot) -> Option<&SealedRecord> {
        self.records.iter().find(|record| record.slot == slot)
    }

    fn record_of(&self, member: u8) -> &SealedRecord {
        self.record(slot_of(member)).unwrap()
    }

    pub fn try_write_with(
        &self,
        present: Option<&SealedRecord>,
        by: u8,
        secret: &MemberSecret,
        key: u32,
        change: Change,
    ) -> Result<SealedRecord, Rejected> {
        let mut rng = NotRandom::default();
        let (roster, keys) = (&self.roster, ring(key));
        Household::write(roster, keys, present, id(by), secret, change, &mut rng)
    }

    pub fn try_write(&self, by: u8, change: Change) -> Result<SealedRecord, Rejected> {
        let slot = match change {
            Change::TimeZone(_) => Slot::Household,
            Change::Away { of, .. } | Change::Profile { of, .. } => Slot::Member(of),
        };
        self.try_write_with(self.record(slot), by, keys_of(by), self.key(), change)
    }

    /// Writes a record and stores it. It must be allowed.
    pub fn makes(&mut self, by: u8, change: Change) {
        let record = self.try_write(by, change).unwrap();
        self.stores(record);
    }

    /// Takes any record, as a server that checks nothing.
    fn stores(&mut self, record: SealedRecord) {
        self.records.retain(|old| old.slot != record.slot);
        self.records.push(record);
    }

    pub fn shown(&self) -> Household {
        Household::open(&self.roster, ring(self.key()), &self.records)
    }

    pub fn member(&self, n: u8) -> Member {
        let mut members = self.shown().members.into_iter();
        members.find(|member| member.id == id(n)).unwrap()
    }

    pub fn name_of(&self, n: u8) -> Option<String> {
        self.member(n).profile.map(|profile| profile.name)
    }

    /// A part as a changed app could make it: signed rightly, and not checked.
    fn part(&self, by: u8, slot: Slot, version: u32, said: &Said) -> Part {
        Part::sign(said, slot, version, id(by), keys_of(by), &self.roster)
    }

    /// The parts of a record that is there.
    fn parts(&self, slot: Slot) -> Vec<Part> {
        let record = self.record(slot).unwrap();
        record.open(id(HOUSEHOLD), ring(self.key())).unwrap()
    }

    /// Whether this record is left out, or anything in it, and only it.
    fn ignores(&self, record: &SealedRecord) -> bool {
        let mut home = self.clone();
        home.stores(record.clone());
        home.shown().ignored == [record.slot]
    }
}

fn settings(name: &str) -> Said {
    Said::Settings(Settings {
        time_zone: name.to_owned(),
    })
}

fn profile(name: &str) -> Said {
    Said::Profile(Profile {
        name: name.to_owned(),
    })
}

/// A record with these parts, sealed as it should be. Nothing is checked.
fn sealed(slot: Slot, version: u32, key: u32, parts: &[Part]) -> SealedRecord {
    let key = ring(4).get(key).unwrap();
    let mut rng = NotRandom::default();
    SealedRecord::seal(id(HOUSEHOLD), slot, version, key, parts, &mut rng)
}

/// The same part after a change, signed again by `by`.
fn signed_again(part: &Part, slot: Slot, by: &MemberSecret, change: impl Fn(&mut Part)) -> Part {
    let mut part = part.clone();
    change(&mut part);
    let message = part.message(id(HOUSEHOLD), slot);
    part.signature = by.signing().sign(SIGN_PURPOSE, &message);
    part
}

/// A record of Sam with this inside instead of parts, sealed as it should be.
fn sealed_bytes(content: &[u8]) -> SealedRecord {
    let mut record = sealed(slot_of(SAM), 1, 1, &[]);
    let about = about(id(HOUSEHOLD), slot_of(SAM), 1, 1);
    let mut rng = NotRandom::default();
    let key = ring(1).newest();
    record.sealed = key.seal(SEAL_PURPOSE, &about, content, &mut rng);
    record
}

#[test]
fn a_household_reads_back_as_written() {
    let mut home = Home::with_names();
    home.makes(SAM, away(SAM, true));

    let expected = Household {
        time_zone: Some("Europe/Paris".to_owned()),
        members: vec![
            person(ALEX, Some("Alex"), Role::Manager),
            Member {
                login: false,
                ..person(KIM, Some("Kim"), Role::Member)
            },
            Member {
                away: true,
                ..person(SAM, Some("Sam"), Role::Member)
            },
        ],
        ignored: vec![],
    };
    assert_eq!(home.shown(), expected);
    let versions = home.records.iter().map(|record| record.version);
    assert_eq!(versions.collect::<Vec<_>>(), [1, 1, 1, 2]);

    // The order in which the server gives the records says nothing.
    home.records.reverse();
    assert_eq!(home.shown(), expected);
}

#[test]
fn a_member_without_a_record_has_no_name() {
    let home = Home::of_three();

    let shown = home.shown();

    assert_eq!(shown.time_zone, None);
    assert!(shown.members.iter().all(|member| member.profile.is_none()));
    assert!(shown.members.iter().all(|member| !member.away));
    assert_eq!(shown.members.len(), 3);
    assert_eq!(shown.ignored, []);
}

#[test]
fn settings_written_by_a_member_are_ignored() {
    let home = Home::with_names();

    // Sealed and signed as it should be, but Sam is not a manager.
    let part = home.part(SAM, Slot::Household, 2, &settings("America/Montreal"));
    let mut fooled = home.clone();
    fooled.stores(sealed(Slot::Household, 2, 1, &[part]));

    let shown = fooled.shown();
    assert_eq!(shown.time_zone, None);
    assert_eq!(shown.ignored, [Slot::Household]);
    assert_eq!(shown.members, home.shown().members);
}

#[test]
fn a_name_written_by_someone_else_is_ignored() {
    let mut home = Home::with_names();
    home.makes(SAM, away(SAM, true));

    // By a manager, for a member with a login, beside a part that is right.
    let mut parts = home.parts(slot_of(SAM));
    parts[0] = home.part(ALEX, slot_of(SAM), 3, &profile("Lou"));
    home.stores(sealed(slot_of(SAM), 3, 1, &parts));

    assert_eq!(home.name_of(SAM), None);
    assert!(home.member(SAM).away);
    assert_eq!(home.shown().ignored, [slot_of(SAM)]);
}

#[test]
fn a_manager_names_a_member_without_a_login() {
    let mut home = Home::of_three();

    home.makes(ALEX, name(KIM, "Kim"));

    assert_eq!(home.name_of(KIM).as_deref(), Some("Kim"));
    // The name stays when Kim gets a login: it was right when it was written.
    home.joins(KIM, Some(KIM));
    assert!(home.member(KIM).login);
    assert_eq!(home.name_of(KIM).as_deref(), Some("Kim"));
    assert_eq!(home.shown().ignored, []);
    // From then on only Kim changes it.
    let refused = Err(Rejected::Refused(crate::Refusal::HasLogin));
    assert_eq!(home.try_write(ALEX, name(KIM, "Lou")), refused);
    home.makes(KIM, name(KIM, "Kimberley"));
    assert_eq!(home.name_of(KIM).as_deref(), Some("Kimberley"));
}

#[test]
fn a_manager_marks_a_member_away_and_the_name_stays_theirs() {
    let mut home = Home::with_names();
    let before = home.parts(slot_of(SAM));

    home.makes(ALEX, away(SAM, true));

    let after = home.parts(slot_of(SAM));
    assert_eq!(after.len(), 2);
    // Byte for byte, with the signature of Sam.
    assert_eq!(after[0], before[0]);
    assert_eq!((after[0].by, after[0].version), (id(SAM), 1));
    assert_eq!((after[1].by, after[1].version), (id(ALEX), 2));
    assert_eq!(home.name_of(SAM).as_deref(), Some("Sam"));
    assert!(home.member(SAM).away);

    // The absence stays with who wrote it when Sam takes another name.
    home.makes(SAM, name(SAM, "Samuel"));
    let last = home.parts(slot_of(SAM));
    assert_eq!((last[0].by, last[0].version), (id(SAM), 3));
    assert_eq!(last[1], after[1]);
}

#[test]
fn a_part_moved_to_another_member_is_ignored() {
    let mut home = Home::with_names();
    // Alex wrote both of these, and was allowed to.
    home.makes(ALEX, name(ALEX, "Alex"));
    home.makes(ALEX, away(KIM, true));
    let of_kim = home.parts(slot_of(KIM));

    let moved = sealed(slot_of(ALEX), 3, 1, &of_kim);
    home.stores(moved);

    assert_eq!(home.name_of(ALEX), None);
    assert!(!home.member(ALEX).away);
    assert_eq!(home.shown().ignored, [slot_of(ALEX)]);
}

#[test]
fn a_part_is_worth_nothing_with_anything_changed() {
    let home = Home::with_names();
    let good = home.part(ALEX, slot_of(KIM), 1, &Said::Away(true));
    assert!(!home.ignores(&sealed(slot_of(KIM), 2, 1, std::slice::from_ref(&good))));

    type Edit = (&'static str, fn(&mut Part));
    // Each of these would be allowed if it were signed so.
    let edits: [Edit; 5] = [
        ("version", |part| part.version = 2),
        ("roster", |part| part.roster = 3),
        ("content", |part| *part.content.last_mut().unwrap() = 0),
        ("kind and content", |part| {
            part.kind = Kind::Profile;
            part.content = profile("Lou").to_bytes();
        }),
        ("signature", |part| {
            let mut bytes = part.signature.as_bytes().to_vec();
            bytes[70] ^= 1;
            part.signature = Signature::from_slice(&bytes).unwrap();
        }),
    ];
    for (what, edit) in edits {
        let mut part = good.clone();
        edit(&mut part);
        assert!(home.ignores(&sealed(slot_of(KIM), 2, 1, &[part])), "{what}");
        if what != "signature" {
            let part = signed_again(&good, slot_of(KIM), keys_of(ALEX), edit);
            assert!(
                !home.ignores(&sealed(slot_of(KIM), 2, 1, &[part])),
                "{what}"
            );
        }
    }

    // Another author: Sam as the one who wrote what Alex did, and the reverse.
    let of_sam = home.part(SAM, slot_of(SAM), 1, &Said::Away(true));
    let mut by_alex = of_sam.clone();
    by_alex.by = id(ALEX);
    assert!(home.ignores(&sealed(slot_of(SAM), 2, 1, &[by_alex])));
    // Another household with the same members.
    let message = good.message(id(HOUSEHOLD + 1), slot_of(KIM));
    let mut elsewhere = good.clone();
    elsewhere.signature = keys_of(ALEX).signing().sign(SIGN_PURPOSE, &message);
    assert!(home.ignores(&sealed(slot_of(KIM), 2, 1, &[elsewhere])));
    // Another purpose.
    let message = good.message(id(HOUSEHOLD), slot_of(KIM));
    let mut misused = good.clone();
    misused.signature = keys_of(ALEX).signing().sign(SEAL_PURPOSE, &message);
    assert!(home.ignores(&sealed(slot_of(KIM), 2, 1, &[misused])));
}

#[test]
fn a_part_is_signed_over_all_that_it_belongs_to() {
    let home = Home::of_three();
    let part = home.part(ALEX, slot_of(KIM), 7, &Said::Away(true));

    // The household, the slot, the kind, the version, the author, the number of
    // the list, then the content.
    let expected = [
        &[HOUSEHOLD; 16][..],
        &[1],
        &[KIM; 16],
        &[3],
        &[0, 0, 0, 7],
        &[ALEX; 16],
        &[0, 0, 0, 4],
        &[1, 1],
    ]
    .concat();
    assert_eq!(part.message(id(HOUSEHOLD), slot_of(KIM)), expected);
    let of_household = part.message(id(HOUSEHOLD), Slot::Household);
    assert_eq!(of_household[..18], [&[HOUSEHOLD; 16][..], &[0, 3]].concat());
}

#[test]
fn a_part_is_only_for_its_own_kind_of_record() {
    let home = Home::with_names();
    let wrong = [
        (slot_of(KIM), settings("UTC")),
        (Slot::Household, profile("Lou")),
        (Slot::Household, Said::Away(true)),
    ];

    for (slot, said) in wrong {
        let part = home.part(ALEX, slot, 2, &said);
        assert!(home.ignores(&sealed(slot, 2, 1, &[part])), "{said:?}");
    }
}

#[test]
fn a_part_has_a_version_up_to_the_one_of_its_record() {
    let home = Home::with_names();

    for (version, right) in [(0, false), (1, true), (4, true), (5, false)] {
        let part = home.part(ALEX, slot_of(KIM), version, &Said::Away(true));
        let record = sealed(slot_of(KIM), 4, 1, &[part]);
        assert_eq!(!home.ignores(&record), right, "version {version}");
    }
    let part = home.part(ALEX, slot_of(KIM), 0, &Said::Away(true));
    assert!(home.ignores(&sealed(slot_of(KIM), 0, 1, &[part])));
}

#[test]
fn of_two_parts_of_a_kind_the_second_is_left_out() {
    let mut home = Home::with_names();
    let parts = ["Lou", "Max"].map(|name| home.part(ALEX, slot_of(KIM), 2, &profile(name)));

    home.stores(sealed(slot_of(KIM), 2, 1, &parts));

    assert_eq!(home.name_of(KIM).as_deref(), Some("Lou"));
    assert_eq!(home.shown().ignored, [slot_of(KIM)]);
}

#[test]
fn a_part_is_judged_by_the_list_of_its_time() {
    let mut home = Home::with_names();
    home.lists(
        ALEX,
        RosterChange::ChangeRole {
            of: id(SAM),
            to: Role::Manager,
        },
    );
    home.makes(SAM, time_zone("America/Montreal"));
    home.makes(SAM, away(KIM, true));
    home.lists(
        ALEX,
        RosterChange::ChangeRole {
            of: id(SAM),
            to: Role::Member,
        },
    );

    // Sam was a manager then.
    let shown = home.shown();
    assert_eq!(shown.time_zone.as_deref(), Some("America/Montreal"));
    assert!(home.member(KIM).away);
    assert_eq!(shown.ignored, []);
    // Entry 5 made Sam a manager, and entry 6 took it back. There is no 0 or 7.
    let good = home.part(SAM, Slot::Household, 3, &settings("UTC"));
    for number in [0, 1, 3, 4, 5, 6, 7, u32::MAX] {
        let dated = signed_again(&good, Slot::Household, keys_of(SAM), |part| {
            part.roster = number;
        });
        let record = sealed(Slot::Household, 3, 1, &[dated]);
        assert_eq!(home.ignores(&record), number != 5, "as of {number}");
    }
}

#[test]
fn what_a_removed_member_wrote_stays_and_they_write_nothing_more() {
    let mut home = Home::with_names();
    home.lists(
        ALEX,
        RosterChange::ChangeRole {
            of: id(SAM),
            to: Role::Manager,
        },
    );
    home.makes(SAM, time_zone("America/Montreal"));

    home.lists(ALEX, RosterChange::Remove { of: id(SAM) });

    let shown = home.shown();
    assert_eq!(shown.time_zone.as_deref(), Some("America/Montreal"));
    assert_eq!(shown.ignored, []);
    // Even with the new key.
    let part = home.part(SAM, Slot::Household, 3, &settings("UTC"));
    for key in [1, 2] {
        let record = sealed(Slot::Household, 3, key, std::slice::from_ref(&part));
        assert!(home.ignores(&record), "key {key}");
    }
}

#[test]
fn a_signature_must_fit_the_keys_of_its_time() {
    let mut home = Home::with_names();
    home.makes(SAM, away(SAM, true));
    home.renews(SAM);
    // What was signed with the old keys stays right.
    assert_eq!(home.shown().ignored, []);
    assert_eq!(home.name_of(SAM).as_deref(), Some("Sam"));

    let part = home.part(SAM, slot_of(SAM), 3, &Said::Away(false));
    let (then, now) = (home.roster.number() - 1, home.roster.number());
    for (number, keys, right) in [
        (then, keys_of(SAM), true),
        (then, keys_of(SAM + 10), false),
        (now, keys_of(SAM), false),
        (now, keys_of(SAM + 10), true),
    ] {
        let dated = signed_again(&part, slot_of(SAM), keys, |part| part.roster = number);
        let record = sealed(slot_of(SAM), 3, 2, &[dated]);
        assert_eq!(!home.ignores(&record), right, "as of {number}");
    }
}

#[test]
fn someone_without_a_login_signs_nothing() {
    let home = Home::with_names();

    // The permission alone would allow it, and Kim has no keys to check with.
    let part = home.part(KIM, slot_of(KIM), 2, &Said::Away(true));

    assert!(home.ignores(&sealed(slot_of(KIM), 2, 1, &[part])));
}

#[test]
fn a_part_under_a_key_older_than_its_list_is_ignored() {
    let mut home = Home::with_names();
    home.makes(SAM, away(SAM, true));
    let before = home.parts(slot_of(SAM));
    home.lists(ALEX, RosterChange::Remove { of: id(KIM) });
    // As of the list that announced key 2, and the name as of the one before.
    let late = home.part(SAM, slot_of(SAM), 3, &Said::Away(true));
    let parts = [before[0].clone(), late];

    let mut old_key = home.clone();
    old_key.stores(sealed(slot_of(SAM), 3, 1, &parts));
    let mut new_key = home;
    new_key.stores(sealed(slot_of(SAM), 3, 2, &parts));

    assert!(!old_key.member(SAM).away);
    assert_eq!(old_key.name_of(SAM).as_deref(), Some("Sam"));
    assert_eq!(old_key.shown().ignored, [slot_of(SAM)]);
    assert!(new_key.member(SAM).away);
    assert_eq!(new_key.shown().ignored, []);
}

#[test]
fn a_change_after_a_removal_is_sealed_with_the_new_key() {
    let mut home = Home::with_names();
    home.makes(SAM, away(SAM, true));
    let before = home.parts(slot_of(SAM));

    home.lists(ALEX, RosterChange::Remove { of: id(KIM) });
    assert_eq!(home.shown().ignored, []);
    home.makes(ALEX, away(SAM, false));

    let record = home.record_of(SAM);
    assert_eq!((record.version, record.key), (3, 2));
    // Who has only the older key opens nothing of it.
    let mut with_old = record.clone();
    assert_eq!(with_old.open(id(HOUSEHOLD), ring(1)), Err(Unread::Broken));
    with_old.key = 1;
    assert_eq!(with_old.open(id(HOUSEHOLD), ring(1)), Err(Unread::Broken));
    // The name came along as it was.
    assert_eq!(home.parts(slot_of(SAM))[0], before[0]);
    assert_eq!(home.shown().ignored, []);
}

#[test]
fn a_record_given_for_another_slot_version_or_household_is_unreadable() {
    let home = Home::with_names();
    let good = home.record_of(SAM);
    let open = |record: &SealedRecord, household| record.open(id(household), ring(2));
    assert!(open(good, HOUSEHOLD).is_ok());

    type Edit = (&'static str, fn(&mut SealedRecord));
    let edits: [Edit; 7] = [
        ("another member", |record| record.slot = slot_of(KIM)),
        ("the household", |record| record.slot = Slot::Household),
        ("version", |record| record.version = 2),
        ("version 0", |record| record.version = 0),
        ("key", |record| record.key = 2),
        ("no key", |record| record.key = 0),
        ("a key to come", |record| record.key = 3),
    ];
    for (what, edit) in edits {
        let mut other = good.clone();
        edit(&mut other);
        assert_eq!(open(&other, HOUSEHOLD), Err(Unread::Broken), "{what}");
    }
    assert_eq!(open(good, HOUSEHOLD + 1), Err(Unread::Broken));
    for place in [0, 1, 30, 4000, STEP - 1] {
        let mut other = good.clone();
        other.sealed[place] ^= 1;
        assert_eq!(open(&other, HOUSEHOLD), Err(Unread::Broken), "{place}");
    }
}

#[test]
fn a_record_is_bound_to_its_key_number() {
    // The same content, sealed with key 1 for a record that says key 2.
    let about = about(id(HOUSEHOLD), slot_of(SAM), 1, 2);
    let mut rng = NotRandom::default();
    let mut record = sealed(slot_of(SAM), 1, 1, &[]);
    assert!(record.open(id(HOUSEHOLD), ring(1)).is_ok());

    record.sealed = ring(1).newest().seal(
        SEAL_PURPOSE,
        &about,
        &fill(&to_bytes(&Vec::<Part>::new())),
        &mut rng,
    );

    assert_eq!(record.open(id(HOUSEHOLD), ring(1)), Err(Unread::Broken));
}

#[test]
fn records_of_the_same_step_have_the_same_size() {
    let mut home = Home::of_three();
    let changes = [
        (SAM, name(SAM, "Al")),
        (SAM, away(SAM, true)),
        (SAM, away(SAM, false)),
        (SAM, name(SAM, "Maximilienne")),
        (SAM, name(SAM, &"👩".repeat(50))),
        (ALEX, away(KIM, true)),
        (ALEX, name(KIM, "Al")),
        (ALEX, time_zone("UTC")),
        (ALEX, time_zone(&"a".repeat(64))),
    ];

    for (by, change) in changes {
        home.makes(by, change);
        let record = home.records.last().unwrap();
        assert_eq!(record.sealed.len(), STEP);
        assert!(record.has_a_right_size());
    }

    // Both parts with the largest numbers and the longest name.
    let parts = [profile(&"👩".repeat(50)), Said::Away(true)].map(|said| {
        let part = home.part(SAM, slot_of(SAM), u32::MAX, &said);
        signed_again(&part, slot_of(SAM), keys_of(SAM), |part| {
            part.roster = u32::MAX
        })
    });
    assert_eq!(sealed(slot_of(SAM), u32::MAX, 4, &parts).sealed.len(), STEP);
}

#[test]
fn content_is_filled_up_to_the_next_step() {
    let most = STEP - sealed_length(8);

    for (length, steps) in [(0, 1), (1, 1), (most, 1), (most + 1, 2), (most + STEP, 2)] {
        let content = vec![7; length];
        let filled = fill(&content);

        assert_eq!(sealed_length(filled.len()), steps * STEP, "{length}");
        assert_eq!(unfill(&filled), Some(&content[..]), "{length}");
    }
}

#[test]
fn a_record_filled_in_another_way_does_not_open() {
    let filled = fill(&to_bytes(&Vec::<Part>::new()));
    let open = |filled: &[u8]| sealed_bytes(filled).open(id(HOUSEHOLD), ring(1));
    assert_eq!(open(&filled), Ok(vec![]));

    // Something hidden behind the content.
    for place in [10, 5000, filled.len() - 1] {
        let mut other = filled.clone();
        other[place] = 1;
        assert_eq!(open(&other), Err(Unread::Broken), "{place}");
    }
    // A length that is not there, or is more than any.
    for length in [filled.len() as u64 - 7, 1 << 32, u64::MAX] {
        let mut other = filled.clone();
        other[..8].copy_from_slice(&length.to_be_bytes());
        assert_eq!(open(&other), Err(Unread::Broken), "{length}");
    }
    // More steps than it takes, or a length between two steps.
    let longer = [&filled[..], &[0; STEP]].concat();
    assert_eq!(open(&longer), Err(Unread::Broken));
    assert_eq!(open(&filled[..filled.len() - 1]), Err(Unread::Broken));
    for short in [0, 7, 8, 9] {
        assert_eq!(unfill(&filled[..short]), None, "{short} bytes");
    }
}

#[test]
fn a_record_has_at_most_four_steps() {
    let home = Home::of_three();
    // Enough parts, all signed rightly, to need as many steps as wanted.
    let part = home.part(SAM, slot_of(SAM), 1, &Said::Away(true));
    let of = |parts| sealed(slot_of(SAM), 1, 1, &vec![part.clone(); parts]);
    let (four, five) = (of(9), of(10));
    assert_eq!((four.sealed.len(), five.sealed.len()), (LARGEST, 5 * STEP));

    assert!(four.has_a_right_size());
    assert!(four.open(id(HOUSEHOLD), ring(1)).is_ok());
    assert!(!five.has_a_right_size());
    assert_eq!(five.open(id(HOUSEHOLD), ring(1)), Err(Unread::Broken));

    for length in [0, 1, STEP - 1, STEP + 1, LARGEST + 1] {
        let mut other = four.clone();
        other.sealed.resize(length, 0);
        assert!(!other.has_a_right_size(), "{length}");
    }
}

#[test]
fn one_bad_record_does_not_hide_the_others() {
    let home = Home::with_names();
    let good = home.shown();

    for place in 0..home.records.len() {
        let mut home = home.clone();
        let bad = &mut home.records[place];
        bad.sealed[100] ^= 1;
        let slot = bad.slot;

        let mut expected = good.clone();
        expected.ignored = vec![slot];
        match slot {
            Slot::Household => expected.time_zone = None,
            Slot::Member(id) => {
                let mut members = expected.members.iter_mut();
                members.find(|member| member.id == id).unwrap().profile = None;
            }
        }
        assert_eq!(home.shown(), expected);
    }
}

#[test]
fn a_record_too_many_is_left_out() {
    let mut home = Home::with_names();
    let mut expected = home.shown();
    let nobody = slot_of(NOBODY);

    // Of someone who is not in the list, though nothing in it is wrong, and a
    // second one of Sam, twice.
    home.records.push(sealed(nobody, 1, 1, &[]));
    let newer = home.try_write(SAM, name(SAM, "Lou")).unwrap();
    home.records.extend([newer.clone(), newer]);

    expected.ignored = vec![nobody, slot_of(SAM)];
    assert_eq!(home.shown(), expected);
}

#[test]
fn a_record_that_says_nothing_is_not_a_fault() {
    let mut home = Home::of_three();
    let before = home.shown();

    home.stores(sealed(slot_of(SAM), 1, 1, &[]));

    assert_eq!(home.shown(), before);
}

#[test]
fn a_part_in_a_form_that_nobody_should_write_is_ignored() {
    let home = Home::with_names();
    let with = |said: Said, content: Vec<u8>| {
        let slot = match said {
            Said::Settings(_) => Slot::Household,
            _ => slot_of(KIM),
        };
        let part = home.part(ALEX, slot, 2, &said);
        let part = signed_again(&part, slot, keys_of(ALEX), |part| {
            part.content.clone_from(&content);
        });
        home.ignores(&sealed(slot, 2, 1, &[part]))
    };
    assert!(!with(Said::Away(true), vec![1, 0]));

    for content in [
        vec![],
        vec![1],
        vec![1, 2],
        vec![1, 1, 0],
        vec![0, 1],
        vec![2, 1],
    ] {
        assert!(with(Said::Away(true), content.clone()), "{content:?}");
    }
    // Signed rightly, with a text that a sound app refuses to write.
    for bad in ["", " Kim", "Kim\u{202e}", "Kim\u{200b}", &"a".repeat(51)] {
        assert!(with(profile("Kim"), profile(bad).to_bytes()), "{bad:?}");
    }
    for bad in ["", "Europe Paris", &"a".repeat(65)] {
        assert!(with(settings("UTC"), settings(bad).to_bytes()), "{bad:?}");
    }
    // A length written in two bytes, and a text that is none.
    let mut longer = profile("Kim").to_bytes();
    longer.splice(1..2, [0x83, 0]);
    assert!(with(profile("Kim"), longer));
    assert!(with(profile("Kim"), vec![1, 1, 0xff]));
}

#[test]
fn what_a_newer_version_wrote_is_not_written_over() {
    let home = Home::with_names();
    let right = home.part(SAM, slot_of(SAM), 2, &profile("Sam"));
    let newer_content = |part: &mut Part| part.content = vec![2, 1, 2, 3];
    let newer = signed_again(&right, slot_of(SAM), keys_of(SAM), newer_content);
    let mut unsigned = right.clone();
    newer_content(&mut unsigned);
    let mut content = to_bytes(&[right]);
    content[0] = 2;

    let in_a_part = sealed(slot_of(SAM), 2, 1, &[newer]);
    let mut in_the_record = sealed_bytes(&fill(&content));
    in_the_record.version = 1;
    for record in [in_a_part, in_the_record] {
        let mut home = home.clone();
        home.stores(record);
        // It says nothing here, and stays for the devices that can read it.
        assert_eq!(home.name_of(SAM), None);
        assert_eq!(home.shown().ignored, [slot_of(SAM)]);
        for change in [away(SAM, true), name(SAM, "Lou")] {
            assert_eq!(home.try_write(SAM, change), Err(Rejected::TooNew));
        }
    }
    // Nobody signed this one, so it is not kept.
    let mut home = home;
    home.stores(sealed(slot_of(SAM), 2, 1, &[unsigned]));
    assert!(home.try_write(SAM, away(SAM, true)).is_ok());
}

#[test]
fn what_is_not_allowed_is_not_carried_over() {
    let mut home = Home::with_names();
    let bad = home.part(ALEX, slot_of(SAM), 2, &profile("Lou"));
    home.stores(sealed(slot_of(SAM), 2, 1, &[bad]));

    home.makes(ALEX, away(SAM, true));

    let parts = home.parts(slot_of(SAM));
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].kind, Kind::Away);
    assert_eq!(home.record_of(SAM).version, 3);
    assert_eq!(home.shown().ignored, []);
}

#[test]
fn a_record_that_does_not_open_is_replaced() {
    let mut home = Home::with_names();
    let mut broken = home.record_of(SAM).clone();
    broken.version = 7;
    home.stores(broken);

    home.makes(SAM, name(SAM, "Samuel"));

    assert_eq!(home.record_of(SAM).version, 8);
    assert_eq!(home.name_of(SAM).as_deref(), Some("Samuel"));
    assert_eq!(home.shown().ignored, []);
}

/// Sam, who is about to be removed, makes household key 2 so that others cannot
/// use it: with a lock for nobody else, or for Kim but not for Alex. Alex has
/// only key 1, and still removes Sam.
#[test]
fn a_member_who_spoils_a_household_key_is_removed_all_the_same() {
    let household = id(HOUSEHOLD);
    for kim_gets_it in [false, true] {
        let mut rng = NotRandom::default();
        let mut home = Home::with_names();
        home.joins(KIM, Some(KIM));
        home.makes(ALEX, away(KIM, true));
        let first = ring(1).newest();
        let mut lock_for = |key: &HouseholdKey, holder: u8| {
            let public = home.roster.public_of(id(holder)).unwrap();
            let lock = key.lock_for(household, id(holder), public, &mut rng);
            lock.unwrap()
        };
        let unlock = |holder: u8, lock: &[u8], roster: &Roster| {
            let with = keys_of(holder).receiving();
            HouseholdKey::unlock(household, id(holder), with, lock, roster.key())
        };

        // The key that Sam announces, and another one that the locks hold.
        let mut others = NotRandom::default();
        // It would begin with the first key again.
        others.fill_bytes(&mut [0; 32]);
        let present = home.roster.key();
        let (second, first_by_second) = first.after(household, present, &mut others).unwrap();
        let (useless, _) = first.after(household, present, &mut others).unwrap();
        let locks = [
            (ALEX, lock_for(&useless, ALEX)),
            (
                KIM,
                lock_for(if kim_gets_it { &second } else { &useless }, KIM),
            ),
        ];
        let (old, new) = (keys_of(SAM), keys_of(SAM + 10));
        let renewed = home.roster.renew(id(SAM), &second, old, new).unwrap();
        home.roster.accept(&renewed).unwrap();
        let unlocked = locks.map(|(holder, lock)| unlock(holder, &lock, &home.roster).is_ok());
        assert_eq!(unlocked, [false, kim_gets_it]);

        // Sam writes with it.
        let of_sam = std::slice::from_ref(&first_by_second);
        let ring_of_sam = KeyRing::open(household, second, of_sam, home.roster.notices()).unwrap();
        let mut writes = |home: &mut Home, by: u8, secret, keys: &KeyRing, change: Change| {
            let slot = match &change {
                Change::TimeZone(_) => Slot::Household,
                Change::Away { of, .. } | Change::Profile { of, .. } => Slot::Member(*of),
            };
            let present = home.record(slot);
            let written = Household::write(
                &home.roster,
                keys,
                present,
                id(by),
                secret,
                change,
                &mut rng,
            );
            home.stores(written.unwrap());
        };
        writes(&mut home, SAM, new, &ring_of_sam, name(SAM, "Samuel"));

        // Alex removes Sam, with a third key made from the first.
        let present = home.roster.key();
        let (third, first_by_third) = first.after(household, present, &mut others).unwrap();
        assert_eq!(third.number(), 3);
        let change = RosterChange::Remove { of: id(SAM) };
        let removed = home
            .roster
            .write(id(ALEX), change, Some(&third), keys_of(ALEX));
        home.roster.accept(&removed.unwrap()).unwrap();
        let mut lock_for = |holder: u8| {
            let public = home.roster.public_of(id(holder)).unwrap();
            let lock = third.lock_for(household, id(holder), public, &mut others);
            lock.unwrap()
        };
        let locks = [ALEX, KIM].map(|holder| (holder, lock_for(holder)));
        let older = [first_by_second, first_by_third];
        let rings = locks.clone().map(|(holder, lock)| {
            let newest = unlock(holder, &lock, &home.roster).unwrap();
            KeyRing::open(household, newest, &older, home.roster.notices()).unwrap()
        });
        writes(
            &mut home,
            ALEX,
            keys_of(ALEX),
            &rings[0],
            time_zone("America/Montreal"),
        );

        // Everything written under 1 and 3 is there, for both.
        for keys in &rings {
            assert_eq!(keys.missing(), [2]);
            let shown = Household::open(&home.roster, keys, &home.records);
            let expected = Household {
                time_zone: Some("America/Montreal".to_owned()),
                members: vec![
                    person(ALEX, Some("Alex"), Role::Manager),
                    Member {
                        away: true,
                        ..person(KIM, Some("Kim"), Role::Member)
                    },
                    Member {
                        present: false,
                        login: false,
                        ..person(SAM, None, Role::Member)
                    },
                ],
                // Written under 2.
                ignored: vec![slot_of(SAM)],
            };
            assert_eq!(shown, expected);
        }

        // Sam has the first two keys, both secrets, and all that the server has.
        let of_sam = Household::open(&home.roster, &ring_of_sam, &home.records);
        assert_eq!(of_sam.time_zone, None);
        assert_eq!(of_sam.ignored, [Slot::Household]);
        for (holder, lock) in &locks {
            for secret in [keys_of(SAM), keys_of(SAM + 10)] {
                for as_holder in [*holder, SAM] {
                    let with = secret.receiving();
                    let key = home.roster.key();
                    let opened = HouseholdKey::unlock(household, id(as_holder), with, lock, key);
                    assert!(opened.is_err());
                }
            }
        }
    }
}

#[test]
fn nothing_follows_the_last_version_or_the_record_of_another() {
    let mut home = Home::of_three();
    home.stores(sealed(slot_of(SAM), u32::MAX - 1, 1, &[]));
    home.makes(SAM, name(SAM, "Sam"));
    assert_eq!(home.record_of(SAM).version, u32::MAX);
    assert_eq!(home.shown().ignored, []);

    let more = home.try_write(SAM, name(SAM, "Lou"));
    assert_eq!(more, Err(Rejected::NoneAfter));

    let of_kim = sealed(slot_of(KIM), 1, 1, &[]);
    let of_household = sealed(Slot::Household, 1, 1, &[]);
    for other in [of_kim, of_household] {
        let written = home.try_write_with(Some(&other), SAM, keys_of(SAM), 1, away(SAM, true));
        assert_eq!(written, Err(Rejected::NoneAfter));
    }
}

#[test]
fn content_cut_or_made_up_is_left_out() {
    let mut rng = NotRandom::default();
    let mut home = Home::with_names();
    let parts = to_bytes(&home.parts(slot_of(SAM)));

    let cuts = (0..parts.len())
        .step_by(7)
        .map(|length| parts[..length].to_vec());
    let longer = [&parts[..], &[0]].concat();
    let random = (0..500).map(|round| {
        let mut bytes = vec![0; usize::try_from(rng.next_u32() % 5000).unwrap()];
        rng.fill_bytes(&mut bytes);
        // Half of them have the format, and a small number of parts.
        if round % 2 == 0 {
            bytes.splice(0..0, [FORMAT, round as u8 % 5]);
        }
        bytes
    });
    // As many parts as a number can say, and no parts.
    let many = vec![1, 0xff, 0xff, 0xff, 0xff, 0x0f];
    let all = cuts.chain([longer, many]).chain(random);
    for bytes in all.collect::<Vec<_>>() {
        home.stores(sealed_bytes(&fill(&bytes)));
        assert_eq!(
            home.shown().ignored,
            [slot_of(SAM)],
            "{} bytes",
            bytes.len()
        );
        assert_eq!(home.name_of(SAM), None);
    }
}

#[test]
fn a_household_key_opens_only_what_it_sealed_for_that_use() {
    let mut rng = NotRandom::default();
    let key = ring(1).newest();
    let sealed = key.seal(SEAL_PURPOSE, b"about", b"content", &mut rng);

    let open = |key: &HouseholdKey, purpose, about| key.open(purpose, about, &sealed);

    assert_eq!(open(key, SEAL_PURPOSE, b"about").unwrap()[..], *b"content");
    assert_eq!(open(key, SIGN_PURPOSE, b"about"), Err(Unreadable));
    assert_eq!(open(key, SEAL_PURPOSE, b"other"), Err(Unreadable));
    let next = ring(2).newest();
    assert_eq!(open(next, SEAL_PURPOSE, b"about"), Err(Unreadable));
}

/// The household's record, and one of a member with both parts.
fn to_store() -> Home {
    let mut home = Home::with_names();
    home.makes(ALEX, away(SAM, true));
    home
}

#[test]
fn stored_forms_still_open() {
    // Made with fixed secrets and randomness. A change that no longer reads them
    // would lose every name.
    let stored = |slot, version, bytes: &[u8]| SealedRecord {
        slot,
        version,
        key: 1,
        sealed: bytes.to_vec(),
    };
    let records = [
        stored(Slot::Household, 1, include_bytes!("stored/household.bin")),
        stored(slot_of(SAM), 2, include_bytes!("stored/member.bin")),
    ];
    let home = Home {
        records: records.to_vec(),
        ..Home::of_three()
    };

    let shown = home.shown();

    assert_eq!(shown.time_zone.as_deref(), Some("Europe/Paris"));
    assert_eq!(home.name_of(SAM).as_deref(), Some("Sam"));
    assert!(home.member(SAM).away);
    assert_eq!(shown.ignored, []);
    // What is made again from the same secrets must be what was stored.
    let again = to_store();
    assert!(again.record(Slot::Household) == Some(&records[0]));
    assert!(again.record_of(SAM) == &records[1]);
}
