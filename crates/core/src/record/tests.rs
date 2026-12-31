//! The tests of `record`, and a household that those of `household` use too.

use std::sync::LazyLock;

use rand_core::Rng;

use super::*;
use crate::Role;
use crate::crypto::test_random::NotRandom;
use crate::crypto::{Unreadable, sealed_length};
use crate::device::Seen;
use crate::household::{Change, Household, Member, Present};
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
static RINGS: LazyLock<Vec<KeyRing>> = LazyLock::new(|| (1..=8).map(make_ring).collect());

fn make_ring(newest: u32) -> KeyRing {
    // The same randomness each time, so the same keys.
    let mut rng = NotRandom::default();
    let mut key = HouseholdKey::first(&mut rng);
    let mut older: Vec<Older> = Vec::new();
    let mut notices = vec![notice(&key)];
    loop {
        let ring = KeyRing::open(id(HOUSEHOLD), vec![key], &older, &notices).unwrap();
        if ring.newest().number() == newest {
            return ring;
        }
        let (next, before) = ring.next(id(HOUSEHOLD), &mut rng).unwrap();
        notices.push(notice(&next));
        older.extend(before);
        key = next;
    }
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

/// The settings of a household in this time zone, whose week begins on Monday.
fn settings_in(time_zone: &str) -> Settings {
    Settings {
        name: "Rue des Lilas".to_owned(),
        time_zone: time_zone.to_owned(),
        first_day: 1,
    }
}

pub(crate) fn time_zone(name: &str) -> Change {
    Change::Settings(settings_in(name))
}

pub(crate) fn zone_of(shown: &Household) -> Option<&str> {
    let settings = shown.settings.as_ref()?;
    Some(&settings.time_zone)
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
        let brings = change.brings_a_key();
        let key = brings.then(|| ring(self.key() + 1).newest());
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
                expires_at: 0,
            },
        );
        let secret = keys_of(member);
        let key = ring(self.key() + 1).newest();
        let joined = self.roster.join(id(number), id(member), key, secret, &link);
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

    /// The present record, for a change that must lose nothing.
    pub fn present(&self, slot: Slot) -> Present<'_> {
        self.record(slot).map_or(Present::None, Present::Keep)
    }

    fn record_of(&self, member: u8) -> &SealedRecord {
        self.record(slot_of(member)).unwrap()
    }

    pub fn try_write_with(
        &self,
        present: Present<'_>,
        by: u8,
        secret: &MemberSecret,
        key: u32,
        change: Change,
    ) -> Result<SealedRecord, Rejected> {
        let mut rng = NotRandom::default();
        let (roster, keys) = (&self.roster, ring(key));
        let seen = Seen::default();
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

    pub fn try_write(&self, by: u8, change: Change) -> Result<SealedRecord, Rejected> {
        let present = self.present(slot_for(&change));
        self.try_write_with(present, by, keys_of(by), self.key(), change)
    }

    /// Writes over the present record, whatever is lost, and stores the new one.
    fn replaces(&mut self, by: u8, change: Change) {
        let present = Present::Replace(self.record(slot_for(&change)).unwrap());
        let written = self.try_write_with(present, by, keys_of(by), self.key(), change);
        self.stores(written.unwrap());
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
        self.shown_as(Given::Together)
    }

    /// What is wrong with the records that are there.
    fn wrong(&self) -> Vec<(Slot, Unread)> {
        let ignored = self.shown().ignored.into_iter();
        ignored.filter(|(_, why)| *why != Unread::Missing).collect()
    }

    fn shown_as(&self, given: Given) -> Household {
        self.shown_after(&mut Seen::default(), given)
    }

    /// On a device that has seen this before.
    fn shown_after(&self, seen: &mut Seen, given: Given) -> Household {
        Household::open(&self.roster, ring(self.key()), &self.records, given, seen)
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

    /// What a device says is wrong with this record in the place of the present
    /// one, where all others are right.
    fn fault_of(&self, record: &SealedRecord) -> Option<Unread> {
        let mut home = self.clone();
        home.stores(record.clone());
        match home.wrong()[..] {
            [] => None,
            [(slot, why)] if slot == record.slot => Some(why),
            ref more => panic!("{more:?}"),
        }
    }

    fn ignores(&self, record: &SealedRecord) -> bool {
        self.fault_of(record).is_some()
    }

    /// Whether the one part of this record counts. If not, that is told.
    fn takes(&self, record: &SealedRecord) -> bool {
        let reading = record.read(&self.roster, ring(self.key()), Given::Together);
        let taken = !reading.parts.is_empty();
        assert!(taken || self.ignores(record));
        taken
    }
}

/// The record that a change is written to.
fn slot_for(change: &Change) -> Slot {
    match change {
        Change::Settings(_) => Slot::Household,
        Change::Away { of, .. } | Change::Profile { of, .. } => Slot::Member(*of),
    }
}

fn settings(name: &str) -> Said {
    Said::Settings(settings_in(name))
}

fn profile(name: &str) -> Said {
    Said::Profile(Profile {
        name: name.to_owned(),
    })
}

/// A record with these parts, sealed as it should be. Nothing is checked.
fn sealed(slot: Slot, version: u32, key: u32, parts: &[Part]) -> SealedRecord {
    let key = ring(8).get(key).unwrap();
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
    let mut record = sealed(slot_of(SAM), 1, 2, &[]);
    let about = about(id(HOUSEHOLD), slot_of(SAM), 1, 2);
    let mut rng = NotRandom::default();
    let key = ring(2).newest();
    record.sealed = key.seal(SEAL_PURPOSE, &about, content, &mut rng);
    record
}

#[test]
fn a_household_reads_back_as_written() {
    let mut home = Home::with_names();
    home.makes(SAM, away(SAM, true));

    let expected = Household {
        settings: Some(settings_in("Europe/Paris")),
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

    assert_eq!(shown.settings, None);
    assert!(shown.members.iter().all(|member| member.profile.is_none()));
    assert!(shown.members.iter().all(|member| !member.away));
    assert_eq!(shown.members.len(), 3);
    assert_eq!(home.wrong(), []);
}

#[test]
fn settings_written_by_a_member_are_ignored() {
    let home = Home::with_names();

    // Sealed and signed as it should be, but Sam is not a manager.
    let part = home.part(SAM, Slot::Household, 2, &settings("America/Montreal"));
    let mut fooled = home.clone();
    fooled.stores(sealed(Slot::Household, 2, 2, &[part]));

    let shown = fooled.shown();
    assert_eq!(shown.settings, None);
    assert_eq!(shown.ignored, [(Slot::Household, Unread::Broken)]);
    assert_eq!(shown.members, home.shown().members);
}

#[test]
fn a_name_written_by_someone_else_is_ignored() {
    let mut home = Home::with_names();
    home.makes(SAM, away(SAM, true));

    // By a manager, for a member with a login, beside a part that is right.
    let mut parts = home.parts(slot_of(SAM));
    parts[0] = home.part(ALEX, slot_of(SAM), 3, &profile("Lou"));
    home.stores(sealed(slot_of(SAM), 3, 2, &parts));

    assert_eq!(home.name_of(SAM), None);
    assert!(home.member(SAM).away);
    assert_eq!(home.shown().ignored, [(slot_of(SAM), Unread::Broken)]);
}

#[test]
fn a_manager_names_a_member_without_a_login() {
    let mut home = Home::of_three();

    home.makes(ALEX, name(KIM, "Kim"));

    assert_eq!(home.name_of(KIM).as_deref(), Some("Kim"));
    assert_eq!(home.wrong(), []);
}

#[test]
fn only_the_member_names_someone_who_has_a_login() {
    let mut home = Home::with_names();
    home.makes(ALEX, away(KIM, true));

    home.joins(KIM, Some(KIM));

    // A name by Alex could be dated back to before, so none counts any more. The
    // absence does: a manager may still write that.
    assert_eq!(home.name_of(KIM), None);
    assert!(home.member(KIM).away);
    assert_eq!(home.shown().ignored, [(slot_of(KIM), Unread::Broken)]);
    let refused = Err(Rejected::Refused(crate::Refusal::HasLogin));
    assert_eq!(home.try_write(ALEX, name(KIM, "Lou")), refused);

    // Kim writes their own over it, and loses nothing else.
    home.makes(KIM, name(KIM, "Kimberley"));
    assert_eq!(home.name_of(KIM).as_deref(), Some("Kimberley"));
    assert!(home.member(KIM).away);
    assert_eq!(home.shown().ignored, []);

    // Alex puts another one there, as of a list where Kim had no login, with an
    // absence that Alex may write.
    let false_name = home.part(ALEX, slot_of(KIM), 1, &profile("Lou"));
    let dated = signed_again(&false_name, slot_of(KIM), keys_of(ALEX), |part| {
        part.roster = home.roster.place_of(4);
    });
    let absence = home.part(ALEX, slot_of(KIM), 4, &Said::Away(true));
    let false_record = sealed(slot_of(KIM), 4, 2, &[dated, absence]);
    let mut fooled = home.clone();
    fooled.stores(false_record.clone());
    assert_eq!(fooled.name_of(KIM), None);
    assert_eq!(fooled.shown().ignored, [(slot_of(KIM), Unread::Broken)]);

    // The same after Kim is gone.
    home.lists(ALEX, RosterChange::Remove { of: id(KIM) });
    assert_eq!(home.name_of(KIM).as_deref(), Some("Kimberley"));
    home.stores(false_record);
    assert_eq!(home.name_of(KIM), None);
    assert_eq!(home.shown().ignored, [(slot_of(KIM), Unread::Broken)]);
}

#[test]
fn a_member_who_never_had_a_login_keeps_the_name_that_a_manager_gave() {
    let mut home = Home::with_names();

    home.lists(ALEX, RosterChange::Remove { of: id(KIM) });

    assert_eq!(home.name_of(KIM).as_deref(), Some("Kim"));
    assert_eq!(home.shown().ignored, []);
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

    let moved = sealed(slot_of(ALEX), 3, 2, &of_kim);
    home.stores(moved);

    assert_eq!(home.name_of(ALEX), None);
    assert!(!home.member(ALEX).away);
    assert_eq!(home.shown().ignored, [(slot_of(ALEX), Unread::Broken)]);
}

#[test]
fn a_part_is_worth_nothing_with_anything_changed() {
    let home = Home::with_names();
    let good = home.part(ALEX, slot_of(KIM), 1, &Said::Away(true));
    assert!(home.takes(&sealed(slot_of(KIM), 2, 2, std::slice::from_ref(&good))));

    type Edit = (&'static str, fn(&mut Part));
    // Each of these would be allowed if it were signed so.
    let edits: [Edit; 4] = [
        ("version", |part| part.version = 2),
        ("content", |part| *part.content.last_mut().unwrap() = 0),
        ("kind and content", |part| {
            part.kind = Kind::Profile as u8;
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
        assert!(!home.takes(&sealed(slot_of(KIM), 2, 2, &[part])), "{what}");
        if what != "signature" {
            let part = signed_again(&good, slot_of(KIM), keys_of(ALEX), edit);
            assert!(home.takes(&sealed(slot_of(KIM), 2, 2, &[part])), "{what}");
        }
    }

    // Another place in the list.
    let earlier = |part: &mut Part| part.roster = home.roster.place_of(3);
    let mut unsigned = good.clone();
    earlier(&mut unsigned);
    assert!(!home.takes(&sealed(slot_of(KIM), 2, 2, &[unsigned])));
    let signed = signed_again(&good, slot_of(KIM), keys_of(ALEX), earlier);
    assert!(home.takes(&sealed(slot_of(KIM), 2, 2, &[signed])));
    // Another author: Sam as the one who wrote what Alex did, and the reverse.
    let of_sam = home.part(SAM, slot_of(SAM), 1, &Said::Away(true));
    let mut by_alex = of_sam.clone();
    by_alex.by = id(ALEX);
    assert!(!home.takes(&sealed(slot_of(SAM), 2, 2, &[by_alex])));
    // Another household with the same members.
    let message = good.message(id(HOUSEHOLD + 1), slot_of(KIM));
    let mut elsewhere = good.clone();
    elsewhere.signature = keys_of(ALEX).signing().sign(SIGN_PURPOSE, &message);
    assert!(!home.takes(&sealed(slot_of(KIM), 2, 2, &[elsewhere])));
    // Another purpose.
    let message = good.message(id(HOUSEHOLD), slot_of(KIM));
    let mut misused = good.clone();
    misused.signature = keys_of(ALEX).signing().sign(SEAL_PURPOSE, &message);
    assert!(!home.takes(&sealed(slot_of(KIM), 2, 2, &[misused])));
}

#[test]
fn a_part_is_signed_over_all_that_it_belongs_to() {
    let home = Home::of_three();
    let part = home.part(ALEX, slot_of(KIM), 7, &Said::Away(true));

    // The household, the slot, the kind, the version, the author, the last entry of
    // the list by its number and fingerprint, then the content.
    let expected = [
        &[HOUSEHOLD; 16][..],
        &[1],
        &[KIM; 16],
        &[3],
        &[0, 0, 0, 7],
        &[ALEX; 16],
        &[0, 0, 0, 4],
        &home.roster.place().fingerprint,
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
        assert!(!home.takes(&sealed(slot, 2, 2, &[part])), "{said:?}");
    }
}

#[test]
fn a_part_has_a_version_up_to_the_one_of_its_record() {
    let home = Home::with_names();

    for (version, right) in [(0, false), (1, true), (4, true), (5, false)] {
        let part = home.part(ALEX, slot_of(KIM), version, &Said::Away(true));
        let record = sealed(slot_of(KIM), 4, 2, &[part]);
        assert_eq!(home.takes(&record), right, "version {version}");
    }
    let part = home.part(ALEX, slot_of(KIM), 0, &Said::Away(true));
    assert!(!home.takes(&sealed(slot_of(KIM), 0, 2, &[part])));
}

#[test]
fn of_two_parts_of_a_kind_the_second_is_left_out() {
    let mut home = Home::with_names();
    let parts = ["Lou", "Max"].map(|name| home.part(ALEX, slot_of(KIM), 2, &profile(name)));

    home.stores(sealed(slot_of(KIM), 2, 2, &parts));

    assert_eq!(home.name_of(KIM).as_deref(), Some("Lou"));
    assert_eq!(home.shown().ignored, [(slot_of(KIM), Unread::Broken)]);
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
    assert_eq!(zone_of(&shown), Some("America/Montreal"));
    assert!(home.member(KIM).away);
    assert_eq!(shown.ignored, []);
    // Entry 5 made Sam a manager, and entry 6 took it back. There is no 0 or 7.
    let good = home.part(SAM, Slot::Household, 3, &settings("UTC"));
    for number in [0, 1, 3, 4, 5, 6, 7, u32::MAX] {
        let dated = signed_again(&good, Slot::Household, keys_of(SAM), |part| {
            part.roster = home.roster.place_of(number);
        });
        let record = sealed(Slot::Household, 3, 2, &[dated]);
        assert_eq!(home.takes(&record), number == 5, "as of {number}");
        if number > 6 {
            // Sam signed it, so there is more to it than a damaged record.
            assert_eq!(home.fault_of(&record), Some(from_another_list(SAM)));
        }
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
    assert_eq!(zone_of(&shown), Some("America/Montreal"));
    assert_eq!(shown.ignored, []);
    // Even with the new key.
    let part = home.part(SAM, Slot::Household, 3, &settings("UTC"));
    for key in [2, 3] {
        let record = sealed(Slot::Household, 3, key, std::slice::from_ref(&part));
        assert!(!home.takes(&record), "key {key}");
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
        let dated = signed_again(&part, slot_of(SAM), keys, |part| {
            part.roster = home.roster.place_of(number);
        });
        let record = sealed(slot_of(SAM), 3, 3, &[dated]);
        assert_eq!(home.takes(&record), right, "as of {number}");
    }
}

#[test]
fn someone_without_a_login_signs_nothing() {
    let home = Home::with_names();

    // The permission alone would allow it, and Kim has no keys to check with.
    let part = home.part(KIM, slot_of(KIM), 2, &Said::Away(true));

    assert!(!home.takes(&sealed(slot_of(KIM), 2, 2, &[part])));
}

#[test]
fn a_part_under_a_key_older_than_its_list_is_ignored() {
    let mut home = Home::with_names();
    home.makes(SAM, away(SAM, true));
    let before = home.parts(slot_of(SAM));
    home.lists(ALEX, RosterChange::Remove { of: id(KIM) });
    // As of the list that announced key 3, and the name as of the one before.
    let late = home.part(SAM, slot_of(SAM), 3, &Said::Away(true));
    let parts = [before[0].clone(), late];

    let mut old_key = home.clone();
    old_key.stores(sealed(slot_of(SAM), 3, 2, &parts));
    let mut new_key = home;
    new_key.stores(sealed(slot_of(SAM), 3, 3, &parts));

    assert!(!old_key.member(SAM).away);
    assert_eq!(old_key.name_of(SAM).as_deref(), Some("Sam"));
    assert_eq!(old_key.shown().ignored, [(slot_of(SAM), Unread::Broken)]);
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
    assert_eq!((record.version, record.key), (3, 3));
    // Who has only the older key opens nothing of it.
    let mut with_old = record.clone();
    assert_eq!(
        with_old.open(id(HOUSEHOLD), ring(2)),
        Err(Unread::MissingKey)
    );
    with_old.key = 2;
    assert_eq!(with_old.open(id(HOUSEHOLD), ring(2)), Err(Unread::Broken));
    // The name came along as it was.
    assert_eq!(home.parts(slot_of(SAM))[0], before[0]);
    assert_eq!(home.shown().ignored, []);
}

#[test]
fn a_record_given_for_another_slot_version_or_household_is_unreadable() {
    let home = Home::with_names();
    let good = home.record_of(SAM);
    let open = |record: &SealedRecord, household| record.open(id(household), ring(3));
    assert!(open(good, HOUSEHOLD).is_ok());

    type Edit = (&'static str, fn(&mut SealedRecord));
    let edits: [Edit; 6] = [
        ("another member", |record| record.slot = slot_of(KIM)),
        ("the household", |record| record.slot = Slot::Household),
        ("version", |record| record.version = 2),
        ("version 0", |record| record.version = 0),
        ("key", |record| record.key = 3),
        ("no key", |record| record.key = 0),
    ];
    for (what, edit) in edits {
        let mut other = good.clone();
        edit(&mut other);
        assert_eq!(open(&other, HOUSEHOLD), Err(Unread::Broken), "{what}");
    }
    let mut to_come = good.clone();
    to_come.key = 4;
    assert_eq!(open(&to_come, HOUSEHOLD), Err(Unread::MissingKey));
    assert_eq!(open(good, HOUSEHOLD + 1), Err(Unread::Broken));
    for place in [0, 1, 30, 4000, STEP - 1] {
        let mut other = good.clone();
        other.sealed[place] ^= 1;
        assert_eq!(open(&other, HOUSEHOLD), Err(Unread::Broken), "{place}");
    }
}

#[test]
fn a_record_is_bound_to_its_key_number() {
    // The same content, sealed with key 2 for a record that says key 3.
    let about = about(id(HOUSEHOLD), slot_of(SAM), 1, 3);
    let mut rng = NotRandom::default();
    let mut record = sealed(slot_of(SAM), 1, 2, &[]);
    assert!(record.open(id(HOUSEHOLD), ring(2)).is_ok());

    record.sealed = ring(2).newest().seal(
        SEAL_PURPOSE,
        &about,
        &fill(&to_bytes(&Vec::<Part>::new())),
        &mut rng,
    );

    assert_eq!(record.open(id(HOUSEHOLD), ring(2)), Err(Unread::Broken));
}

fn longest_settings() -> Settings {
    Settings {
        name: "👩".repeat(50),
        time_zone: "a".repeat(64),
        first_day: 7,
    }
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
        (ALEX, Change::Settings(longest_settings())),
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
            part.roster = home.roster.place_of(u32::MAX);
        })
    });
    assert_eq!(sealed(slot_of(SAM), u32::MAX, 5, &parts).sealed.len(), STEP);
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
    let open = |filled: &[u8]| sealed_bytes(filled).open(id(HOUSEHOLD), ring(2));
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
    let of = |parts| sealed(slot_of(SAM), 1, 2, &vec![part.clone(); parts]);
    let (four, five) = (of(9), of(10));
    assert_eq!((four.sealed.len(), five.sealed.len()), (LARGEST, 5 * STEP));

    assert!(four.has_a_right_size());
    assert!(four.open(id(HOUSEHOLD), ring(2)).is_ok());
    assert!(!five.has_a_right_size());
    assert_eq!(five.open(id(HOUSEHOLD), ring(2)), Err(Unread::Broken));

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
        expected.ignored = vec![(slot, Unread::Broken)];
        match slot {
            Slot::Household => expected.settings = None,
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
    home.records.push(sealed(nobody, 1, 2, &[]));
    let newer = home.try_write(SAM, name(SAM, "Lou")).unwrap();
    home.records.extend([newer.clone(), newer]);

    expected.ignored = vec![(nobody, Unread::Broken), (slot_of(SAM), Unread::Broken)];
    assert_eq!(home.shown(), expected);
}

#[test]
fn a_record_that_nobody_answers_for_is_listed() {
    let mut home = Home::with_names();
    let old = home.parts(Slot::Household);
    home.makes(ALEX, time_zone("America/Montreal"));
    let resealed = |parts: &[Part]| sealed(Slot::Household, 9, 2, parts);
    let faults = |record: &SealedRecord| record.read(&home.roster, ring(2), Given::Together).faults;
    let nobody = (None, Unread::Broken);

    // Anyone with the household key can seal these. Nobody signed for version 9.
    let of_alex = sealed(slot_of(ALEX), 9, 2, &[]);
    for record in [resealed(&old), resealed(&[]), of_alex] {
        assert_eq!(faults(&record), [nobody]);
        assert_eq!(home.fault_of(&record), Some(Unread::Broken));
    }
    // What was signed is still told, with the fault beside it.
    let mut fooled = home.clone();
    fooled.stores(resealed(&old));
    assert_eq!(zone_of(&fooled.shown()), Some("Europe/Paris"));

    // A part for version 9 must be allowed to count for that.
    let by_sam = home.part(SAM, Slot::Household, 9, &settings("UTC"));
    let both = resealed(&[old[0].clone(), by_sam]);
    assert!(faults(&both).contains(&nobody));
    // One that is only too new does count.
    let by_alex = home.part(ALEX, Slot::Household, 9, &settings("UTC"));
    let newer = signed_again(&by_alex, Slot::Household, keys_of(ALEX), |part| {
        part.content = vec![2, 7];
    });
    let kind = Some(Kind::Settings as u8);
    assert_eq!(faults(&resealed(&[newer])), [(kind, Unread::TooNew)]);
}

/// This member signed something as of another list.
fn from_another_list(member: u8) -> Unread {
    Unread::OtherList(Some(id(member)))
}

/// Two people, whom a dishonest server keeps on two lists that are equally long.
/// Each is right in itself.
fn on_two_lists() -> [Home; 2] {
    [7, 8].map(|added| {
        let mut home = Home::with_names();
        home.lists(ALEX, RosterChange::Add { member: id(added) });
        home
    })
}

#[test]
fn a_part_from_another_list_is_told_apart() {
    let [mut of_alex, mut of_sam] = on_two_lists();
    assert_eq!(of_alex.roster.number(), of_sam.roster.number());
    of_sam.makes(SAM, name(SAM, "Samuel"));

    of_alex.records = of_sam.records.clone();

    let told = |home: &Home| {
        let ignored = home.shown().ignored.into_iter();
        let mut ignored = ignored.filter(|(slot, _)| *slot == slot_of(SAM));
        ignored.next().map(|(_, why)| why)
    };
    assert_eq!(told(&of_alex), Some(from_another_list(SAM)));
    assert_eq!(told(&of_sam), None);
    // Nor is it written over without a word.
    let kept = of_alex.try_write(ALEX, away(SAM, true));
    assert_eq!(kept, Err(Rejected::Unread(from_another_list(SAM))));

    // Only from its author: anyone could say the rest.
    let mut unsigned = of_sam.parts(slot_of(SAM));
    unsigned[0].signature = of_sam.parts(slot_of(ALEX))[0].signature.clone();
    let false_one = sealed(slot_of(SAM), 2, 2, &unsigned);
    assert_eq!(of_alex.record(slot_of(SAM)).unwrap().version, 2);
    of_alex.stores(false_one);
    assert_eq!(told(&of_alex), Some(Unread::Broken));
}

/// Anyone with the household key can seal a record again, with a part that says
/// anything. It must not make devices wait for ever for a list that never comes.
#[test]
fn a_part_that_nobody_signed_answers_for_nothing() {
    let home = Home::with_names();
    let mut part = home.part(SAM, slot_of(SAM), 2, &Said::Away(true));
    part.roster.number = u32::MAX;

    let false_one = sealed(slot_of(SAM), 2, 2, &[part]);

    let faults = false_one
        .read(&home.roster, ring(2), Given::Together)
        .faults;
    assert!(faults.contains(&(None, Unread::Broken)), "{faults:?}");
    let apart = false_one.read(&home.roster, ring(2), Given::Apart).faults;
    assert!(apart.contains(&(None, Unread::Broken)), "{apart:?}");
    // The list came with the records, so there is no later one.
    assert_eq!(home.fault_of(&false_one), Some(Unread::Broken));
}

#[test]
fn a_record_that_is_missing_is_told() {
    let mut home = Home::with_names();
    home.lists(ALEX, RosterChange::Remove { of: id(KIM) });
    home.records.clear();

    // Not that of a former member, who may have been forgotten.
    let missing = [Slot::Household, slot_of(ALEX), slot_of(SAM)];
    assert_eq!(
        home.shown().ignored,
        missing.map(|slot| (slot, Unread::Missing))
    );
    home.makes(ALEX, time_zone("Europe/Paris"));
    let missing = [slot_of(ALEX), slot_of(SAM)];
    assert_eq!(
        home.shown().ignored,
        missing.map(|slot| (slot, Unread::Missing))
    );
}

/// The ring of someone who has key 3 and never got those before.
fn ring_with_a_gap() -> KeyRing {
    let notices = [1, 2, 3].map(|number| notice(ring(number).newest()));
    let own = vec![ring(3).newest().copy()];
    let ring = KeyRing::open(id(HOUSEHOLD), own, &[], &notices).unwrap();
    assert_eq!(ring.missing(), [1, 2]);
    ring
}

#[test]
fn a_record_under_a_missing_key_is_not_written_over_without_a_word() {
    let mut home = Home::with_names();
    home.lists(ALEX, RosterChange::Remove { of: id(KIM) });
    let gap = ring_with_a_gap();
    let write = |present: Present<'_>| {
        let mut rng = NotRandom::default();
        let (by, secret) = (id(ALEX), keys_of(ALEX));
        Household::write(
            &home.roster,
            &gap,
            present,
            by,
            secret,
            &Seen::default(),
            away(SAM, true),
            &mut rng,
        )
    };

    let mut seen = Seen::default();
    let shown = Household::open(
        &home.roster,
        &gap,
        &home.records,
        Given::Together,
        &mut seen,
    );
    assert_eq!(shown.ignored.len(), 4);
    assert!(
        shown
            .ignored
            .iter()
            .all(|(_, why)| *why == Unread::MissingKey)
    );
    let present = home.record_of(SAM);
    let kept = write(Present::Keep(present));
    assert_eq!(kept, Err(Rejected::Unread(Unread::MissingKey)));

    // Asked for, the name is lost and the absence is there for everyone.
    let written = write(Present::Replace(present)).unwrap();
    assert_eq!((written.version, written.key), (2, 3));
    home.stores(written);
    assert_eq!(home.name_of(SAM), None);
    assert!(home.member(SAM).away);
    assert_eq!(home.shown().ignored, []);
}

/// The server gives a record that is newer than the list which it gives with it: it
/// holds back the end of the list.
#[test]
fn a_record_newer_than_the_list_is_not_written_over_without_a_word() {
    let old_list = Home::with_names().roster;
    let mut same_key = Home::with_names();
    same_key.lists(ALEX, RosterChange::Add { member: id(7) });
    let mut other_key = Home::with_names();
    other_key.lists(ALEX, RosterChange::Remove { of: id(KIM) });

    // A key that the list does not announce says as much, though nothing inside can be
    // checked: an honest server takes no such record.
    for (mut home, why) in [
        (same_key, from_another_list(SAM)),
        (other_key, Unread::OtherList(None)),
    ] {
        home.makes(SAM, name(SAM, "Samuel"));
        home.roster = old_list.clone();

        assert_eq!(home.shown().ignored, [(slot_of(SAM), why)]);
        // A device that has the list from before only has to fetch it again.
        let apart = home.shown_as(Given::Apart).ignored;
        assert_eq!(apart, [(slot_of(SAM), Unread::OlderList)]);
        let kept = home.try_write(ALEX, away(SAM, true));
        assert_eq!(kept, Err(Rejected::Unread(why)));
        home.replaces(ALEX, away(SAM, true));
        assert_eq!(home.record_of(SAM).version, 3);
        assert!(home.member(SAM).away);
    }
}

#[test]
fn the_reason_that_can_be_put_right_is_told_first() {
    let home = Home::with_names();
    let good = home.part(SAM, slot_of(SAM), 2, &Said::Away(true));
    let edited = |edit: fn(&mut Part)| signed_again(&good, slot_of(SAM), keys_of(SAM), edit);
    let newer = edited(|part| part.content = vec![2]);
    let elsewhere = edited(|part| part.roster.number = 5);
    let broken = edited(|part| part.content = vec![]);
    let told = |parts: &[Part]| home.fault_of(&sealed(slot_of(SAM), 2, 2, parts));

    let (g, n, o, b) = (good.clone(), newer, elsewhere, broken);
    assert_eq!(told(std::slice::from_ref(&g)), None);
    assert_eq!(told(&[g.clone(), b.clone()]), Some(Unread::Broken));
    assert_eq!(told(&[b.clone(), n.clone(), g]), Some(Unread::TooNew));
    let all = [b, n, o];
    assert_eq!(told(&all), Some(from_another_list(SAM)));
    // The same when it is about writing.
    let mut home = home.clone();
    home.stores(sealed(slot_of(SAM), 2, 2, &all));
    let kept = home.try_write(SAM, name(SAM, "Lou"));
    assert_eq!(kept, Err(Rejected::Unread(from_another_list(SAM))));
}

#[test]
fn a_part_of_an_unknown_kind_is_left_out_alone() {
    let mut home = Home::with_names();
    let mut parts = home.parts(slot_of(SAM));
    let absence = home.part(SAM, slot_of(SAM), 2, &Said::Away(true));
    let of_kind = |kind: u8, by: u8| {
        signed_again(&absence, slot_of(SAM), keys_of(by), |part| {
            part.kind = kind;
            part.content = b"whatever".to_vec();
        })
    };

    for kind in [0, 4, 77, 255] {
        parts.truncate(1);
        parts.push(of_kind(kind, SAM));
        home.stores(sealed(slot_of(SAM), 2, 2, &parts));

        assert_eq!(home.name_of(SAM).as_deref(), Some("Sam"), "{kind}");
        assert_eq!(home.shown().ignored, [(slot_of(SAM), Unread::TooNew)]);
        // Nor is it dropped without a word.
        for change in [away(SAM, true), name(SAM, "Lou")] {
            let kept = home.try_write(SAM, change);
            assert_eq!(kept, Err(Rejected::Unread(Unread::TooNew)));
        }
    }
    // Signed by someone else than it says, it is no newer version's.
    parts[1] = of_kind(77, ALEX);
    let forged = sealed(slot_of(SAM), 2, 2, &parts);
    assert_eq!(home.fault_of(&forged), Some(Unread::Broken));

    home.replaces(ALEX, away(SAM, true));
    assert_eq!(home.name_of(SAM).as_deref(), Some("Sam"));
    assert!(home.member(SAM).away);
    assert_eq!(home.shown().ignored, []);
}

/// A kind that is not known here says nothing of who may write it. But whoever may write
/// nothing at all in a record cannot answer for it either, or a server and one member
/// could make every device refuse the honest record for good.
#[test]
fn an_unknown_part_counts_only_from_who_may_write_in_that_record() {
    let present = Home::with_names();
    let mut removed = present.clone();
    removed.lists(ALEX, RosterChange::Remove { of: id(SAM) });
    // As a changed app makes it, as of the list in which Sam was here.
    let unknown = |by: u8, slot: Slot| {
        let part = present.part(by, slot, u32::MAX, &Said::Away(true));
        let part = signed_again(&part, slot, keys_of(by), |part| part.kind = 77);
        sealed(slot, u32::MAX, 2, &[part])
    };
    let mut later = present.clone();
    later.lists(ALEX, RosterChange::Add { member: id(NOBODY) });
    later.makes(ALEX, name(NOBODY, "Lou"));

    let cases = [
        ("a plain member", &present, SAM, Slot::Household, &present),
        ("a plain member", &present, SAM, slot_of(KIM), &present),
        ("a removed one", &removed, SAM, Slot::Household, &removed),
        ("a removed one", &removed, SAM, slot_of(KIM), &removed),
        ("an unknown slot", &present, ALEX, slot_of(NOBODY), &later),
    ];
    for (what, home, by, slot, honest) in cases {
        let mut seen = Seen::default();
        let mut fooled = home.clone();
        fooled.stores(unknown(by, slot));
        let shown = fooled.shown_after(&mut seen, Given::Together);
        let told = (slot, Unread::Broken);
        assert!(shown.ignored.contains(&told), "{what}: {:?}", shown.ignored);

        // The honest record opens afterwards.
        let shown = honest.shown_after(&mut seen, Given::Together);
        assert_eq!(shown, honest.shown(), "{what}, {slot:?}");
    }

    // From someone who may write there, a newer version may have made it.
    for (by, slot) in [
        (ALEX, Slot::Household),
        (ALEX, slot_of(KIM)),
        (SAM, slot_of(SAM)),
    ] {
        assert_eq!(present.fault_of(&unknown(by, slot)), Some(Unread::TooNew));
    }
}

#[test]
fn a_format_number_does_not_block_a_record_for_good() {
    let mut home = Home::with_names();
    let mut content = to_bytes(&home.parts(slot_of(SAM)));
    content[0] = 255;
    home.stores(sealed_bytes(&fill(&content)));

    let kept = home.try_write(SAM, name(SAM, "Samuel"));
    assert_eq!(kept, Err(Rejected::Unread(Unread::TooNew)));

    home.replaces(SAM, name(SAM, "Samuel"));
    assert_eq!(home.name_of(SAM).as_deref(), Some("Samuel"));
    assert_eq!(home.record_of(SAM).version, 2);
    assert_eq!(home.shown().ignored, []);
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
        !home.takes(&sealed(slot, 2, 2, &[part]))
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
fn what_a_newer_version_wrote_is_not_written_over_without_a_word() {
    let mut home = Home::with_names();
    home.makes(SAM, away(SAM, true));
    let mut parts = home.parts(slot_of(SAM));
    let newer_content = |part: &mut Part| part.content = vec![2, 1, 2, 3];
    let newer = signed_again(&parts[0], slot_of(SAM), keys_of(SAM), newer_content);
    let mut unsigned = parts[0].clone();
    newer_content(&mut unsigned);

    parts[0] = newer;
    home.stores(sealed(slot_of(SAM), 2, 2, &parts));
    // The name says nothing here, and stays for the devices that can read it.
    assert_eq!(home.name_of(SAM), None);
    assert!(home.member(SAM).away);
    assert_eq!(home.shown().ignored, [(slot_of(SAM), Unread::TooNew)]);
    for change in [away(SAM, false), name(SAM, "Lou")] {
        let kept = home.try_write(SAM, change);
        assert_eq!(kept, Err(Rejected::Unread(Unread::TooNew)));
    }
    // Asked for, only that is lost.
    home.replaces(SAM, name(SAM, "Lou"));
    assert_eq!(home.name_of(SAM).as_deref(), Some("Lou"));
    assert!(home.member(SAM).away);

    // Nobody signed this one, so no newer version made it.
    parts[0] = unsigned;
    let forged = sealed(slot_of(SAM), 2, 2, &parts);
    assert_eq!(home.fault_of(&forged), Some(Unread::Broken));
}

#[test]
fn what_is_not_allowed_is_not_carried_over() {
    let mut home = Home::with_names();
    let right = home.part(ALEX, slot_of(SAM), 2, &Said::Away(true));
    let bad = home.part(ALEX, slot_of(SAM), 2, &profile("Lou"));
    home.stores(sealed(slot_of(SAM), 2, 2, &[bad, right.clone()]));

    // Whether there was a name is not known, so it is not lost without a word.
    let kept = home.try_write(ALEX, away(SAM, false));
    assert_eq!(kept, Err(Rejected::Unread(Unread::Broken)));
    // A new name takes its place in any case.
    let mut renamed = home.clone();
    renamed.makes(SAM, name(SAM, "Samuel"));
    assert_eq!(renamed.parts(slot_of(SAM))[1], right);
    assert_eq!(renamed.shown().ignored, []);

    home.replaces(ALEX, away(SAM, false));
    let parts = home.parts(slot_of(SAM));
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].kind, Kind::Away as u8);
    assert_eq!(home.record_of(SAM).version, 3);
    assert_eq!(home.shown().ignored, []);
}

#[test]
fn a_damaged_record_is_not_written_over_without_a_word() {
    let mut home = Home::with_names();
    let mut damaged = home.record_of(SAM).clone();
    damaged.sealed[100] ^= 1;
    home.stores(damaged);

    for change in [away(SAM, true), name(SAM, "Samuel")] {
        let kept = home.try_write(SAM, change);
        assert_eq!(kept, Err(Rejected::Unread(Unread::Broken)));
    }

    home.replaces(SAM, name(SAM, "Samuel"));
    assert_eq!(home.record_of(SAM).version, 2);
    assert_eq!(home.name_of(SAM).as_deref(), Some("Samuel"));
    assert_eq!(home.shown().ignored, []);
}

#[test]
fn a_record_that_nobody_answers_for_is_not_written_over_without_a_word() {
    let mut home = Home::with_names();
    let name_of_sam = home.parts(slot_of(SAM));
    home.stores(sealed(slot_of(SAM), 9, 2, &name_of_sam));

    let kept = home.try_write(ALEX, away(SAM, true));
    assert_eq!(kept, Err(Rejected::Unread(Unread::Broken)));

    home.replaces(ALEX, away(SAM, true));
    // What can be read is carried over all the same.
    assert_eq!(home.parts(slot_of(SAM))[0], name_of_sam[0]);
    assert_eq!(home.record_of(SAM).version, 10);
    assert_eq!(home.shown().ignored, []);
}

#[test]
fn nothing_follows_the_last_version_or_the_record_of_another() {
    let mut home = Home::of_three();
    let part = home.part(SAM, slot_of(SAM), u32::MAX - 1, &Said::Away(true));
    home.stores(sealed(slot_of(SAM), u32::MAX - 1, 2, &[part]));
    home.makes(SAM, name(SAM, "Sam"));
    assert_eq!(home.record_of(SAM).version, u32::MAX);
    assert_eq!(home.wrong(), []);

    let more = home.try_write(SAM, name(SAM, "Lou"));
    assert_eq!(more, Err(Rejected::NoneAfter));

    let of_kim = sealed(slot_of(KIM), 1, 2, &[]);
    let of_household = sealed(Slot::Household, 1, 2, &[]);
    for other in [of_kim, of_household] {
        for present in [Present::Keep(&other), Present::Replace(&other)] {
            let written = home.try_write_with(present, SAM, keys_of(SAM), 2, away(SAM, true));
            assert_eq!(written, Err(Rejected::NoneAfter));
        }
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
    let read = |record: &SealedRecord| record.read(&home.roster, ring(2), Given::Together);
    for bytes in all.collect::<Vec<_>>() {
        let reading = read(&sealed_bytes(&fill(&bytes)));
        assert!(reading.parts.is_empty(), "{} bytes", bytes.len());
        assert!(reading.fault().is_some(), "{} bytes", bytes.len());
    }
    // What is whole is taken, or the above would say nothing.
    assert_eq!(read(&sealed_bytes(&fill(&parts))).parts.len(), 1);

    // The same as a household shows it.
    let cut = sealed_bytes(&fill(&parts[..parts.len() - 1]));
    assert!(home.ignores(&cut));
    home.stores(cut);
    assert_eq!(home.name_of(SAM), None);
}

#[test]
fn a_household_key_opens_only_what_it_sealed_for_that_use() {
    let mut rng = NotRandom::default();
    let key = ring(2).newest();
    let sealed = key.seal(SEAL_PURPOSE, b"about", b"content", &mut rng);

    let open = |key: &HouseholdKey, purpose, about| key.open(purpose, about, &sealed);

    assert_eq!(open(key, SEAL_PURPOSE, b"about").unwrap()[..], *b"content");
    assert_eq!(open(key, SIGN_PURPOSE, b"about"), Err(Unreadable));
    assert_eq!(open(key, SEAL_PURPOSE, b"other"), Err(Unreadable));
    let next = ring(3).newest();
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
        key: 2,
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

    assert_eq!(shown.settings, Some(settings_in("Europe/Paris")));
    assert_eq!(home.name_of(SAM).as_deref(), Some("Sam"));
    assert!(home.member(SAM).away);
    assert_eq!(home.wrong(), []);
    // What is made again from the same secrets must be what was stored.
    let again = to_store();
    assert!(again.record(Slot::Household) == Some(&records[0]));
    assert!(again.record_of(SAM) == &records[1]);
}
