//! The tests of `roster`.

use std::sync::LazyLock;

use super::entry::{FORMAT, SECOND_PURPOSE, SIGN_PURPOSE};
use super::*;
use crate::crypto::test_random::NotRandom;
use crate::crypto::{ReceivingPublic, Signature, Signing, SigningPublic};
use crate::keys::KeyRing;
use rand_core::Rng;

const HOUSEHOLD: u8 = 100;
/// The founder.
const ALEX: u8 = 1;
/// Joins with a link.
const SAM: u8 = 2;
/// Added by name, without a login.
const KIM: u8 = 3;
/// Someone else who joins, where one is needed.
const LEE: u8 = 4;
const NOBODY: u8 = 9;
/// Invitations. The link of each has the secret of the same number.
const FIRST: u8 = 21;
const SECOND: u8 = 22;
const THIRD: u8 = 23;
/// When all of them end. No rule of the list looks at it.
const EXPIRES: i64 = 1_800_000_000;

fn id(n: u8) -> Id {
    Id::from_bytes([n; 16])
}

// Keys take most of the time, so they are made once for all tests.
static MEMBERS: LazyLock<Vec<MemberSecret>> = LazyLock::new(|| {
    let secrets = (0..20).map(|n| MemberSecret::from_slice(&[n; 32]).unwrap());
    secrets.collect()
});
static LINKS: LazyLock<Vec<LinkSecret>> = LazyLock::new(|| {
    let secrets = (20..30).map(|n| LinkSecret::from_slice(&[n; 32]).unwrap());
    secrets.collect()
});
static KEYS: LazyLock<Vec<HouseholdKey>> = LazyLock::new(|| {
    let mut rng = NotRandom::default();
    let mut keys = vec![HouseholdKey::first(&mut rng)];
    let mut notices = vec![notice(&keys[0])];
    for _ in 1..16 {
        let last = vec![keys.last().unwrap().copy()];
        let ring = KeyRing::open(id(HOUSEHOLD), last, &[], &notices).unwrap();
        let (next, _) = ring.next(id(HOUSEHOLD), &mut rng).unwrap();
        notices.push(notice(&next));
        keys.push(next);
    }
    keys
});

/// The keys of member `n`. Those that they renew to are at `n + 10`.
fn secret(n: u8) -> &'static MemberSecret {
    &MEMBERS[usize::from(n)]
}

fn link(n: u8) -> &'static LinkSecret {
    &LINKS[usize::from(n - 20)]
}

/// Household key number `n`.
fn key(n: u32) -> &'static HouseholdKey {
    &KEYS[usize::try_from(n).unwrap() - 1]
}

fn add(member: u8) -> RosterChange {
    RosterChange::Add { member: id(member) }
}

fn invite(invitation: u8, to: Option<u8>) -> RosterChange {
    RosterChange::Invite {
        invitation: id(invitation),
        to: to.map(id),
        public: link(invitation).public(),
        expires_at: EXPIRES,
    }
}

fn cancel(invitation: u8) -> RosterChange {
    RosterChange::CancelInvitation {
        invitation: id(invitation),
    }
}

fn role(of: u8, to: Role) -> RosterChange {
    RosterChange::ChangeRole { of: id(of), to }
}

fn remove(of: u8) -> RosterChange {
    RosterChange::Remove { of: id(of) }
}

fn renew(public: Public) -> RosterChange {
    RosterChange::RenewKeys { public }
}

fn person(n: u8, role: Role, login: bool) -> Person {
    Person {
        id: id(n),
        role,
        login,
    }
}

/// A household with all its entries. Whatever is written here must be accepted.
#[derive(Clone)]
struct Home {
    roster: Roster,
    entries: Vec<SignedEntry>,
}

impl Home {
    /// Alex alone.
    fn new() -> Self {
        let founded = Roster::found(id(HOUSEHOLD), id(ALEX), secret(ALEX), key(1));
        let (roster, first) = founded.unwrap();
        Self {
            roster,
            entries: vec![first],
        }
    }

    /// Alex, who is the manager, Sam, and Kim without a login.
    fn of_three() -> Self {
        let mut home = Self::new();
        home.does(ALEX, add(KIM));
        home.does(ALEX, invite(FIRST, None));
        home.joins(FIRST, SAM);
        home
    }

    /// The same with Sam as a manager too.
    fn of_two_managers() -> Self {
        let mut home = Self::of_three();
        home.does(ALEX, role(SAM, Role::Manager));
        home
    }

    fn take(&mut self, written: Result<SignedEntry, Refused>) {
        let entry = written.unwrap();
        assert_eq!(self.roster.accept(&entry), Ok(()));
        self.entries.push(entry);
    }

    /// The next household key, for the changes that bring one.
    fn next_key(&self, change: &RosterChange) -> Option<&'static HouseholdKey> {
        change.brings_a_key().then(|| self.key_to_come())
    }

    fn key_to_come(&self) -> &'static HouseholdKey {
        key(self.roster.key().number + 1)
    }

    fn try_write(&self, by: u8, change: RosterChange) -> Result<SignedEntry, Refused> {
        let key = self.next_key(&change);
        self.roster.write(id(by), change, key, secret(by))
    }

    fn does(&mut self, by: u8, change: RosterChange) {
        self.take(self.try_write(by, change));
    }

    fn try_join(&self, invitation: u8, member: u8) -> Result<SignedEntry, Refused> {
        self.try_join_with(invitation, member, link(invitation))
    }

    fn try_join_with(
        &self,
        invitation: u8,
        member: u8,
        link: &LinkSecret,
    ) -> Result<SignedEntry, Refused> {
        let (invitation, key) = (id(invitation), self.key_to_come());
        self.roster
            .join(invitation, id(member), key, secret(member), link)
    }

    fn joins(&mut self, invitation: u8, member: u8) {
        self.take(self.try_join(invitation, member));
    }

    fn renews(&mut self, by: u8) {
        let next = key(self.roster.key().number + 1);
        let (present, new) = (secret(by), secret(by + 10));
        self.take(self.roster.renew(id(by), next, present, new));
    }

    fn read_again(&self) -> Result<Roster, Refused> {
        read(&self.entries, &self.roster.anchor())
    }

    /// The identifiers of the open invitations.
    fn open(&self) -> Vec<Id> {
        let invitations = self.roster.invitations();
        invitations.iter().map(|open| open.id).collect()
    }

    /// The entry that would come next, with nothing checked.
    fn next(&self, by: u8, change: RosterChange, key: Option<&HouseholdKey>) -> Entry {
        Entry {
            household: id(HOUSEHOLD),
            number: self.roster.number() + 1,
            previous: self.roster.end(),
            by: id(by),
            change,
            key: key.map(notice),
        }
    }

    /// Refused for this reason, and nothing at all has moved.
    fn refuses(&mut self, entry: &SignedEntry, why: Refused, what: &str) {
        let before = self.roster.clone();
        assert_eq!(self.roster.accept(entry), Err(why), "{what}");
        assert_eq!(self.roster, before, "{what}");
    }
}

/// One of each kind of change. After it: Alex, with other keys, and Sam are
/// managers, Kim is gone, and nothing is open.
static HISTORY: LazyLock<Home> = LazyLock::new(|| {
    let mut home = Home::of_two_managers();
    home.does(SAM, invite(SECOND, Some(KIM)));
    home.does(ALEX, invite(THIRD, None));
    home.does(SAM, cancel(THIRD));
    home.renews(ALEX);
    home.does(SAM, remove(KIM));
    home
});

/// Every change that is allowed, of each kind and for each case that the rules know.
/// Whatever these rules become, this list must be taken as it is.
static ALLOWED: LazyLock<Home> = LazyLock::new(|| {
    const FOURTH: u8 = 24;
    const FIFTH: u8 = 25;
    let mut home = Home::new();
    home.does(ALEX, add(KIM));
    home.does(ALEX, add(LEE));
    // Someone new comes in, and one who was added by name, with a second link open.
    home.does(ALEX, invite(FIRST, None));
    home.joins(FIRST, SAM);
    home.does(ALEX, invite(SECOND, Some(KIM)));
    home.does(ALEX, invite(THIRD, Some(KIM)));
    home.joins(SECOND, KIM);
    // A manager more, who takes the role from the other, who took it from themself.
    home.does(ALEX, role(SAM, Role::Manager));
    home.does(ALEX, role(ALEX, Role::Member));
    home.does(SAM, role(ALEX, Role::Manager));
    home.does(SAM, role(ALEX, Role::Member));
    // A plain member and a manager take other keys.
    home.renews(ALEX);
    home.renews(SAM);
    let sam = |home: &Home, change: RosterChange| {
        let (by, key) = (id(SAM), home.next_key(&change));
        home.roster.write(by, change, key, secret(SAM + 10))
    };
    // One link is cancelled, and one ends with whom it was for.
    for change in [
        invite(FOURTH, None),
        cancel(FOURTH),
        invite(FIFTH, Some(LEE)),
        remove(LEE),
        role(KIM, Role::Manager),
        // A member, and a manager.
        remove(ALEX),
        remove(KIM),
    ] {
        home.take(sam(&home, change));
    }
    home
});

/// The household before entry `number` of the history.
fn before(number: u32) -> Home {
    let entries = &HISTORY.entries[..usize::try_from(number).unwrap() - 1];
    Home {
        roster: read(entries, &HISTORY.roster.anchor()).unwrap(),
        entries: entries.to_vec(),
    }
}

/// Whose secret has this signing key. All the secrets of the tests are known.
fn holder(public: &Public) -> &'static Signing {
    let members = MEMBERS.iter().map(MemberSecret::signing);
    members
        .chain(LINKS.iter().map(LinkSecret::signing))
        .find(|signing| signing.public() == public.sign)
        .unwrap()
}

fn sign_bytes(entry: Vec<u8>, by: &Signing, second: Option<&Signing>) -> SignedEntry {
    SignedEntry {
        signature: by.sign(SIGN_PURPOSE, &entry),
        second: second.map(|key| key.sign(SECOND_PURPOSE, &entry)),
        entry,
    }
}

/// Who must sign an entry for its signatures to be right, whatever it says.
/// Where nobody can be right, someone signs.
fn right_signers(roster: &Roster, entry: &Entry) -> (&'static Signing, Option<&'static Signing>) {
    let author = roster
        .public_of(entry.by)
        .map_or(secret(NOBODY).signing(), holder);
    match &entry.change {
        RosterChange::Found { public, .. } => (holder(public), None),
        RosterChange::Join {
            invitation, public, ..
        } => {
            let link = roster
                .invitation(*invitation)
                .map_or(link(29).signing(), |open| holder(&open.public));
            (holder(public), Some(link))
        }
        RosterChange::RenewKeys { public } => (author, Some(holder(public))),
        _ => (author, None),
    }
}

fn sign_rightly(roster: &Roster, entry: &Entry) -> SignedEntry {
    let (by, second) = right_signers(roster, entry);
    sign_bytes(entry.to_bytes(), by, second)
}

/// As a device that knows only the founding.
fn read(entries: &[SignedEntry], anchor: &Anchor) -> Result<Roster, Refused> {
    let founding = Place {
        number: 1,
        fingerprint: anchor.0,
    };
    Roster::read(entries, anchor, &founding)
}

/// The fingerprint that a list with this first entry would be known by.
fn anchor_of(first: &SignedEntry) -> Anchor {
    Anchor(first.fingerprint())
}

const NOT_A_MEMBER: Refused = Refused::NotAllowed(Refusal::NotAMember);
const NO_LOGIN: Refused = Refused::NotAllowed(Refusal::NoLogin);

#[test]
fn a_household_from_its_founding_to_a_removal() {
    let home = &*HISTORY;

    // As a device does with what it receives.
    let roster = home.read_again().unwrap();

    assert_eq!(roster, home.roster);
    let people = [
        person(ALEX, Role::Manager, true),
        person(SAM, Role::Manager, true),
    ];
    assert_eq!(roster.people(), people);
    assert_eq!(
        roster.public_of(id(ALEX)),
        Some(&secret(ALEX + 10).public())
    );
    assert_eq!(roster.public_of(id(SAM)), Some(&secret(SAM).public()));
    for gone in [KIM, NOBODY] {
        assert_eq!(roster.public_of(id(gone)), None);
    }
    assert!(roster.invitations().is_empty());
    let notices = [1, 2, 3, 4, 5].map(|number| notice(key(number)));
    assert_eq!(roster.notices(), notices);
    assert_eq!(roster.key(), &notices[4]);
    assert_eq!(roster.number(), 10);
    assert_eq!(roster.anchor(), anchor_of(&home.entries[0]));
}

#[test]
fn an_earlier_number_gives_the_members_of_then() {
    let roster = &HISTORY.roster;
    let alex = person(ALEX, Role::Manager, true);
    let kim = person(KIM, Role::Member, false);
    let sam = |role| person(SAM, role, true);
    let (sam, manager) = (sam(Role::Member), sam(Role::Manager));
    let expected = [
        vec![alex],
        vec![alex, kim],
        vec![alex, kim],
        vec![alex, kim, sam],
        vec![alex, kim, manager],
        vec![alex, kim, manager],
        vec![alex, kim, manager],
        vec![alex, kim, manager],
        vec![alex, kim, manager],
        vec![alex, manager],
    ];

    for (number, people) in (1..).zip(expected) {
        let view = roster.at(number).unwrap();
        assert_eq!(view.people(), people, "after {number}");
        assert_eq!(before(number + 1).roster.people(), people, "after {number}");
        let keys_of_alex = secret(if number < 9 { ALEX } else { ALEX + 10 }).public();
        assert_eq!(view.public_of(id(ALEX)), Some(&keys_of_alex));
        let keys_of_sam = (number >= 4).then(|| secret(SAM).public());
        assert_eq!(view.public_of(id(SAM)), keys_of_sam.as_ref());
        assert_eq!(view.public_of(id(KIM)), None);
    }
    for number in [0, 11, u32::MAX] {
        assert!(roster.at(number).is_none(), "{number}");
    }
}

#[test]
fn an_earlier_number_gives_the_household_key_of_then() {
    // Sam joins with entry 4, a link is cancelled with 8, Alex renews their keys
    // with 9, and Kim is removed with 10.
    let expected = [1, 1, 1, 2, 2, 2, 2, 3, 4, 5];

    for (number, announced) in (1..).zip(expected) {
        let view = HISTORY.roster.at(number).unwrap();
        assert_eq!(view.key(), &notice(key(announced)), "after {number}");
        assert_eq!(view.key(), before(number + 1).roster.key());
    }
}

#[test]
fn everyone_is_listed_in_the_order_in_which_they_came() {
    let roster = &HISTORY.roster;

    assert_eq!(roster.everyone(), [ALEX, KIM, SAM].map(id));
    assert_eq!(roster.household(), id(HOUSEHOLD));
}

#[test]
fn someone_is_known_as_they_were_last() {
    let mut home = Home::of_two_managers();
    let sam = person(SAM, Role::Manager, true);
    let kim = person(KIM, Role::Member, false);
    assert_eq!(home.roster.last_of(id(SAM)), Some(sam));

    for gone in [SAM, KIM] {
        home.does(ALEX, remove(gone));
    }
    home.does(ALEX, add(LEE));

    // Just before their removal, whatever came later.
    assert_eq!(home.roster.last_of(id(SAM)), Some(sam));
    assert_eq!(home.roster.last_of(id(KIM)), Some(kim));
    assert_eq!(home.roster.last_of(id(NOBODY)), None);
}

#[test]
fn a_former_member_had_keys_at_the_time() {
    let mut home = Home::of_three();
    home.does(ALEX, remove(SAM));

    let (then, now) = (home.roster.at(4).unwrap(), home.roster.at(5).unwrap());

    assert_eq!(then.public_of(id(SAM)), Some(&secret(SAM).public()));
    assert_eq!(now.public_of(id(SAM)), None);
    assert_eq!(home.roster.public_of(id(SAM)), None);
}

#[test]
fn a_member_added_by_name_gets_a_login() {
    let mut home = Home::of_three();
    home.does(ALEX, add(LEE));
    home.does(ALEX, invite(SECOND, Some(KIM)));
    home.does(ALEX, invite(THIRD, Some(KIM)));
    // Only as the member that the invitation names, not even as another without
    // a login.
    for other in [LEE, SAM, ALEX] {
        assert_eq!(home.try_join(SECOND, other), Err(Refused::Broken));
    }

    home.joins(SECOND, KIM);

    let expected = [
        person(ALEX, Role::Manager, true),
        person(KIM, Role::Member, true),
        person(SAM, Role::Member, true),
        person(LEE, Role::Member, false),
    ];
    assert_eq!(home.roster.people(), expected);
    // The other link would give someone else Kim's place.
    assert!(home.open().is_empty());
    assert_eq!(home.try_join(THIRD, KIM), Err(NOT_A_MEMBER));
}

#[test]
fn an_invitation_never_replaces_the_keys_of_a_member() {
    // The rules leave no such invitation open. If one ever were, by mistake:
    let mut home = Home::of_three();
    home.does(ALEX, invite(SECOND, Some(KIM)));
    home.roster.invited[1].invitation.to = Some(id(SAM));

    let key = home.key_to_come();
    let joined = home
        .roster
        .join(id(SECOND), id(SAM), key, secret(LEE), link(SECOND));

    assert_eq!(joined, Err(Refused::Broken));
}

type Answer = Result<(), Refusal>;

/// Each change in a household of three, with the answer to Sam, who is a
/// member, and to Alex, who is the only manager.
fn table() -> Vec<(RosterChange, Answer, Answer)> {
    use Refusal::*;
    let ok = Ok(());
    let no = Err(NotAManager);
    let unknown = Err(UnknownMember);
    let (member, manager) = (Role::Member, Role::Manager);
    vec![
        (add(LEE), no, ok),
        (invite(SECOND, None), no, ok),
        (invite(SECOND, Some(ALEX)), no, Err(HasLogin)),
        (invite(SECOND, Some(SAM)), no, Err(HasLogin)),
        (invite(SECOND, Some(KIM)), no, ok),
        (invite(SECOND, Some(NOBODY)), no, unknown),
        (cancel(THIRD), no, ok),
        (role(ALEX, member), no, Err(LastManager)),
        (role(SAM, manager), no, ok),
        (role(KIM, member), no, Err(NoLogin)),
        (role(KIM, manager), no, Err(NoLogin)),
        (role(NOBODY, manager), no, unknown),
        (remove(ALEX), no, Err(LastManager)),
        (remove(SAM), no, ok),
        (remove(KIM), no, ok),
        (remove(NOBODY), no, unknown),
        (renew(secret(LEE).public()), ok, ok),
    ]
}

#[test]
fn every_forbidden_change_is_refused() {
    let mut home = Home::of_three();
    home.does(ALEX, invite(THIRD, None));

    for (change, to_member, to_manager) in table() {
        let answers = [
            (SAM, to_member),
            (ALEX, to_manager),
            // Someone without a login has no keys, and a stranger is nobody.
            (KIM, Err(Refusal::NoLogin)),
            (NOBODY, Err(Refusal::NotAMember)),
        ];
        for (by, answer) in answers {
            let what = format!("{change:?} by {by}");
            let entry = home.next(by, change.clone(), home.next_key(&change));
            let signed = sign_rightly(&home.roster, &entry);
            match answer {
                Ok(()) => assert_eq!(home.roster.clone().accept(&signed), Ok(()), "{what}"),
                Err(why) => home.refuses(&signed, Refused::NotAllowed(why), &what),
            }
            // Who writes hears the same. `renew` writes the other kind.
            if !matches!(change, RosterChange::RenewKeys { .. }) {
                let written = home.try_write(by, change.clone());
                assert_eq!(written.map(|_| ()), answer.map_err(Refused::NotAllowed));
            }
        }
    }
}

#[test]
fn a_removed_member_can_do_nothing_and_cannot_be_changed() {
    let mut home = Home::of_two_managers();
    home.does(ALEX, remove(SAM));

    assert_eq!(home.try_write(SAM, add(LEE)), Err(NOT_A_MEMBER));
    let renewed = home
        .roster
        .renew(id(SAM), key(4), secret(SAM), secret(SAM + 10));
    assert_eq!(renewed, Err(NOT_A_MEMBER));
    let unknown = Err(Refused::NotAllowed(Refusal::UnknownMember));
    for change in [
        role(SAM, Role::Manager),
        remove(SAM),
        invite(SECOND, Some(SAM)),
    ] {
        assert_eq!(home.try_write(ALEX, change), unknown);
    }
    // Nor does the identifier come back.
    assert_eq!(home.try_write(ALEX, add(SAM)), Err(Refused::Broken));
}

#[test]
fn a_second_manager_can_act_at_once() {
    let mut home = Home::of_two_managers();

    home.does(SAM, remove(ALEX));

    let expected = [
        person(KIM, Role::Member, false),
        person(SAM, Role::Manager, true),
    ];
    assert_eq!(home.roster.people(), expected);
    // The one removed no longer counts as a manager.
    let last = Err(Refused::NotAllowed(Refusal::LastManager));
    assert_eq!(home.try_write(SAM, role(SAM, Role::Member)), last);
}

#[test]
fn nobody_removes_themself() {
    // They would have made the key that is meant to keep them out.
    let mut home = Home::of_two_managers();

    for by in [ALEX, SAM] {
        assert_eq!(home.try_write(by, remove(by)), Err(Refused::Broken));
        let entry = home.next(by, remove(by), Some(key(3)));
        let signed = sign_rightly(&home.roster, &entry);
        home.refuses(&signed, Refused::Broken, "by themself");
    }
}

#[test]
fn a_change_signed_by_someone_else_is_refused() {
    for (number, signed) in (1..).zip(&HISTORY.entries) {
        let entry = signed.read().unwrap();
        // The household as it was, or nothing for the founding.
        let mut home = (number > 1).then(|| before(number));
        let mut refuses = |false_one: &SignedEntry, what: &str| match &mut home {
            Some(home) => home.refuses(false_one, Refused::Broken, what),
            None => {
                let read = read(std::slice::from_ref(false_one), &anchor_of(false_one));
                assert_eq!(read, Err(Refused::Broken), "{what}");
            }
        };
        let stranger = secret(NOBODY).signing();
        let by_stranger = stranger.sign(SIGN_PURPOSE, &signed.entry);

        let first_false = SignedEntry {
            signature: by_stranger.clone(),
            ..signed.clone()
        };
        refuses(&first_false, &format!("entry {number}, first"));
        // The right key, but for something else.
        let signer = match &entry.change {
            RosterChange::Found { public, .. } | RosterChange::Join { public, .. } => {
                holder(public)
            }
            _ => holder(before(number).roster.public_of(entry.by).unwrap()),
        };
        let other_use = SignedEntry {
            signature: signer.sign(SECOND_PURPOSE, &signed.entry),
            ..signed.clone()
        };
        refuses(&other_use, &format!("entry {number}, for another use"));

        // A second signature that is missing, false, or not asked for.
        let seconds = if signed.second.is_some() {
            let first_again = signer.sign(SECOND_PURPOSE, &signed.entry);
            vec![
                None,
                Some(stranger.sign(SECOND_PURPOSE, &signed.entry)),
                Some(first_again),
            ]
        } else {
            vec![
                Some(signer.sign(SECOND_PURPOSE, &signed.entry)),
                Some(signed.signature.clone()),
            ]
        };
        for (place, second) in seconds.into_iter().enumerate() {
            let second_false = SignedEntry {
                second,
                ..signed.clone()
            };
            refuses(&second_false, &format!("entry {number}, second {place}"));
        }
    }
}

#[test]
fn a_list_with_an_entry_changed_removed_or_swapped_is_refused() {
    let entries = &HISTORY.entries;
    let anchor = HISTORY.roster.anchor();
    let read = |entries: &[SignedEntry]| read(entries, &anchor);
    assert!(read(entries).is_ok());

    for place in 0..entries.len() {
        let mut changed = entries.clone();
        // The last byte is in the change or in the key's fingerprint.
        *changed[place].entry.last_mut().unwrap() ^= 1;
        assert!(read(&changed).is_err(), "entry {place} changed");

        let mut twice = entries.clone();
        twice.insert(place, entries[place].clone());
        assert!(read(&twice).is_err(), "entry {place} twice");

        // Without the last one it is a list as it was before: see `continues`.
        if place + 1 < entries.len() {
            let mut removed = entries.clone();
            removed.remove(place);
            assert!(read(&removed).is_err(), "entry {place} removed");

            let mut swapped = entries.clone();
            swapped.swap(place, place + 1);
            assert!(read(&swapped).is_err(), "entry {place} swapped");
        }
    }
    assert_eq!(read(&[]), Err(Refused::Broken));
}

#[test]
fn a_change_of_any_byte_is_refused() {
    for (number, signed) in (2..).zip(&HISTORY.entries[1..]) {
        let mut roster = before(number).roster;
        // Public keys are long, and one byte of them is like another.
        let step = if signed.entry.len() < 200 { 1 } else { 61 };
        for place in (0..signed.entry.len()).step_by(step) {
            let mut changed = signed.clone();
            changed.entry[place] ^= 1;
            assert!(roster.accept(&changed).is_err(), "byte {place} of {number}");
        }
        assert_eq!(roster.accept(signed), Ok(()));
    }
}

#[test]
fn another_household_is_refused_by_the_anchor() {
    // The server founds a household of its own, with the invitation that someone
    // holds the link of.
    let household = id(HOUSEHOLD);
    let founded = Roster::found(household, id(ALEX), secret(NOBODY), key(1));
    let (mut roster, first) = founded.unwrap();
    let invited = roster.write(id(ALEX), invite(FIRST, None), None, secret(NOBODY));
    let entries = [first, invited.unwrap()];
    assert_eq!(roster.accept(&entries[1]), Ok(()));
    let mut home = Home::new();
    home.does(ALEX, invite(FIRST, None));

    // In itself the list is good.
    let its_own = read(&entries, &roster.anchor()).unwrap();
    assert_eq!(its_own.invitations()[0].public, link(FIRST).public());
    let read = read(&entries, &home.roster.anchor());
    assert_eq!(read, Err(Refused::Broken));
    // Nor does one go on where the other began.
    home.refuses(&entries[1], Refused::OutOfDate, "from the other household");
}

#[test]
fn nobody_joins_without_the_link() {
    let mut home = Home::new();
    home.does(ALEX, invite(FIRST, None));
    let first = id(FIRST);

    // Not with another link, and not for an invitation that does not exist.
    let joined = home.try_join_with(FIRST, SAM, link(SECOND));
    assert_eq!(joined, Err(Refused::Broken));
    let joined = home.try_join_with(SECOND, SAM, link(SECOND));
    assert_eq!(joined, Err(NOT_A_MEMBER));

    let entry = home.try_join(FIRST, SAM).unwrap();
    let without = SignedEntry {
        second: None,
        ..entry.clone()
    };
    home.refuses(&without, Refused::Broken, "without the link");
    // Someone who saw it on its way cannot put their own keys in.
    let mut stolen = entry.read().unwrap();
    stolen.change = RosterChange::Join {
        invitation: first,
        member: id(SAM),
        public: secret(NOBODY).public(),
    };
    let stolen = SignedEntry {
        second: entry.second.clone(),
        ..sign_bytes(stolen.to_bytes(), secret(NOBODY).signing(), None)
    };
    home.refuses(&stolen, Refused::Broken, "with other keys");

    assert_eq!(home.roster.accept(&entry), Ok(()));
}

#[test]
fn a_link_works_once() {
    let mut home = Home::of_three();

    assert_eq!(home.try_join(FIRST, LEE), Err(NOT_A_MEMBER));
    let change = RosterChange::Join {
        invitation: id(FIRST),
        member: id(LEE),
        public: secret(LEE).public(),
    };
    let (by, second) = (secret(LEE).signing(), link(FIRST).signing());
    let entry = home.next(LEE, change, Some(key(3)));
    let again = sign_bytes(entry.to_bytes(), by, Some(second));
    home.refuses(&again, NOT_A_MEMBER, "a second time");
    // Nor can it be made again under the same identifier or for the same link.
    for (invitation, link_of) in [(FIRST, SECOND), (SECOND, FIRST)] {
        let change = RosterChange::Invite {
            invitation: id(invitation),
            to: None,
            public: link(link_of).public(),
            expires_at: EXPIRES,
        };
        assert_eq!(home.try_write(ALEX, change), Err(Refused::Broken));
    }
}

#[test]
fn a_cancelled_link_does_not_work() {
    let mut home = Home::of_three();
    home.does(ALEX, invite(SECOND, None));
    home.does(ALEX, invite(THIRD, None));

    home.does(ALEX, cancel(SECOND));

    assert_eq!(home.open(), [id(THIRD)]);
    assert_eq!(home.try_join(SECOND, LEE), Err(NOT_A_MEMBER));
    assert_eq!(home.try_write(ALEX, cancel(SECOND)), Err(Refused::Broken));
    home.joins(THIRD, LEE);
}

#[test]
fn the_link_of_who_is_no_manager_any_more_stops_working() {
    // Removed, or a plain member again: with the link they could come back in under
    // another name, and stay after a removal.
    for closes in [remove(SAM), role(SAM, Role::Member)] {
        let mut home = Home::of_two_managers();
        home.does(SAM, invite(SECOND, None));
        home.does(ALEX, invite(THIRD, None));
        assert_eq!(home.open(), [id(SECOND), id(THIRD)]);

        home.does(ALEX, closes);

        assert_eq!(home.open(), [id(THIRD)]);
        assert_eq!(home.try_join(SECOND, LEE), Err(NOT_A_MEMBER));
        // Someone else's still works.
        home.joins(THIRD, LEE);
    }
}

#[test]
fn the_links_for_a_removed_member_stop_working() {
    let mut home = Home::of_three();
    home.does(ALEX, invite(SECOND, Some(KIM)));
    home.does(ALEX, invite(THIRD, None));

    home.does(ALEX, remove(KIM));

    assert_eq!(home.open(), [id(THIRD)]);
    assert_eq!(home.try_join(SECOND, KIM), Err(NOT_A_MEMBER));
}

#[test]
fn the_links_of_a_lost_device_stop_working() {
    let mut home = Home::of_two_managers();
    home.does(SAM, invite(SECOND, None));
    home.does(ALEX, invite(THIRD, None));

    home.renews(ALEX);

    assert_eq!(home.open(), [id(SECOND)]);
    assert_eq!(home.try_join(THIRD, LEE), Err(NOT_A_MEMBER));
    home.joins(SECOND, LEE);
}

#[test]
fn a_lost_device_can_change_nothing_any_more() {
    let mut home = Home::of_three();
    home.renews(ALEX);

    // `try_write` signs with the old keys.
    assert_eq!(home.try_write(ALEX, add(LEE)), Err(Refused::Broken));
    let back = home
        .roster
        .renew(id(ALEX), key(4), secret(ALEX), secret(LEE));
    assert_eq!(back, Err(Refused::Broken));

    let new = secret(ALEX + 10);
    let written = home.roster.write(id(ALEX), add(LEE), None, new);
    home.take(written);
}

/// Keys of which each half belongs to someone else.
fn halves(sign: &Public, receive: &Public) -> Public {
    Public {
        sign: sign.sign.clone(),
        receive: receive.receive.clone(),
    }
}

#[test]
fn nobody_renews_to_a_key_that_is_not_theirs() {
    let mut home = Home::of_three();
    let (sam, new) = (secret(SAM), secret(SAM + 10));
    // The other's keys are announced, so take someone who is not here yet: only
    // the second signature tells.
    let entry = home.next(SAM, renew(secret(LEE).public()), Some(key(3)));
    for second in [None, Some(sam.signing()), Some(new.signing())] {
        let signed = sign_bytes(entry.to_bytes(), sam.signing(), second);
        home.refuses(&signed, Refused::Broken, "not the holder of the new keys");
    }
    // Nor does `write`, which has no second secret.
    let written = home.roster.write(
        id(SAM),
        renew(secret(LEE).public()),
        Some(key(3)),
        secret(SAM),
    );
    assert_eq!(written, Err(Refused::Broken));
}

#[test]
fn nobody_announces_keys_or_half_of_them_that_were_announced_before() {
    let mut home = Home::of_two_managers();
    home.does(ALEX, invite(SECOND, None));
    home.renews(ALEX);
    let new = secret(LEE).public();
    // Present, replaced, of a used link and of an open one.
    let known = [
        secret(SAM).public(),
        secret(ALEX + 10).public(),
        secret(ALEX).public(),
        link(FIRST).public(),
        link(SECOND).public(),
    ];
    home.does(SAM, invite(THIRD, None));

    for (place, known) in known.iter().enumerate() {
        let taken = [known.clone(), halves(known, &new), halves(&new, known)];
        for (half, public) in taken.into_iter().enumerate() {
            let changes = [
                (SAM, renew(public.clone()), Some(key(4))),
                (
                    SAM,
                    RosterChange::Invite {
                        invitation: id(24),
                        to: None,
                        public: public.clone(),
                        expires_at: EXPIRES,
                    },
                    None,
                ),
                (
                    LEE,
                    RosterChange::Join {
                        invitation: id(THIRD),
                        member: id(LEE),
                        public,
                    },
                    Some(key(4)),
                ),
            ];
            for (by, change, key) in changes {
                let what = format!("{change:?}, keys {place}, part {half}");
                let entry = home.next(by, change, key);
                let signed = sign_rightly(&home.roster, &entry);
                home.refuses(&signed, Refused::Broken, &what);
            }
        }
    }
}

#[test]
fn nobody_founds_a_household_that_everyone_would_refuse() {
    let found = |household, member, number| {
        Roster::found(id(household), id(member), secret(ALEX), key(number)).map(|_| ())
    };

    assert_eq!(found(HOUSEHOLD, ALEX, 1), Ok(()));
    assert_eq!(found(0, ALEX, 1), Err(Refused::Broken));
    assert_eq!(found(HOUSEHOLD, 0, 1), Err(Refused::Broken));
    assert_eq!(found(HOUSEHOLD, ALEX, 2), Err(Refused::Broken));
}

/// The entry that announces these keys, for each kind that does, signed by the
/// holder of the signing keys of Lee. With what comes before it.
fn announcing(public: &Public) -> Vec<(Home, SignedEntry)> {
    let mut home = Home::of_three();
    home.does(ALEX, invite(SECOND, None));
    let (lee, public) = (secret(LEE).signing(), public.clone());
    let changes = [
        RosterChange::Found {
            member: id(LEE),
            public: public.clone(),
        },
        RosterChange::Invite {
            invitation: id(THIRD),
            to: None,
            public: public.clone(),
            expires_at: EXPIRES,
        },
        RosterChange::Join {
            invitation: id(SECOND),
            member: id(LEE),
            public: public.clone(),
        },
        renew(public),
    ];
    let entries = changes.map(|change| {
        let (by, key, signer, second) = match &change {
            RosterChange::Invite { .. } => (ALEX, None, secret(ALEX).signing(), None),
            RosterChange::Join { .. } => (LEE, Some(key(3)), lee, Some(link(SECOND).signing())),
            RosterChange::RenewKeys { .. } => (SAM, Some(key(3)), secret(SAM).signing(), Some(lee)),
            _ => (LEE, Some(key(1)), lee, None),
        };
        let mut entry = home.next(by, change, key);
        if matches!(entry.change, RosterChange::Found { .. }) {
            (entry.number, entry.previous) = (1, NONE_BEFORE);
        }
        (home.clone(), sign_bytes(entry.to_bytes(), signer, second))
    });
    entries.to_vec()
}

#[test]
fn keys_that_cannot_be_used_are_refused() {
    // Whoever announced them could keep everyone else from being removed, as the
    // next household key has to be locked to each member.
    let good = secret(LEE).public();
    let mut no_signature = good.sign.as_bytes().to_vec();
    // The neutral point, with which a signature would fit anything.
    no_signature[..32].fill(0);
    no_signature[0] = 1;
    let unusable = [
        Public {
            receive: ReceivingPublic::from_slice(&[0xff; 1216]).unwrap(),
            ..good.clone()
        },
        Public {
            sign: SigningPublic::from_slice(&no_signature).unwrap(),
            ..good.clone()
        },
    ];
    let answers = |public: &Public| {
        let entries = announcing(public).into_iter();
        entries.map(|(mut home, signed)| match signed.read().unwrap().change {
            RosterChange::Found { .. } => {
                read(std::slice::from_ref(&signed), &anchor_of(&signed)).map(|_| ())
            }
            _ => home.roster.accept(&signed),
        })
    };

    assert_eq!(answers(&good).collect::<Vec<_>>(), [Ok(()); 4]);
    for public in &unusable {
        let expected = [Err(Refused::Broken); 4];
        assert_eq!(answers(public).collect::<Vec<_>>(), expected);
    }
}

#[test]
fn two_changes_made_at_once_cannot_both_be_accepted() {
    let mut home = Home::of_two_managers();
    let by_alex = home.try_write(ALEX, add(LEE)).unwrap();
    let by_sam = home.try_write(SAM, remove(KIM)).unwrap();

    assert_eq!(home.roster.accept(&by_alex), Ok(()));
    home.refuses(&by_sam, Refused::OutOfDate, "the second");
    home.refuses(&by_alex, Refused::OutOfDate, "the first again");

    // Made again after a look at the first.
    home.does(SAM, remove(KIM));
}

/// Such changes would make the list longer for ever, each with a new household key,
/// and no limit counts them.
#[test]
fn a_role_that_someone_has_already_is_not_given_again() {
    let mut home = Home::of_two_managers();
    for (of, has, other) in [
        (ALEX, Role::Manager, Role::Member),
        (SAM, Role::Manager, Role::Member),
    ] {
        assert_eq!(home.try_write(ALEX, role(of, has)), Err(Refused::Broken));
        assert!(home.try_write(ALEX, role(of, other)).is_ok());
    }
    home.does(ALEX, role(SAM, Role::Member));
    let again = home.try_write(ALEX, role(SAM, Role::Member));
    assert_eq!(again, Err(Refused::Broken));
}

/// Whoever, or whatever link, must not open what comes next: every change that sees
/// to that has to bring a new household key.
#[test]
fn a_new_key_comes_with_just_these_changes() {
    let mut home = Home::of_two_managers();
    home.does(ALEX, invite(SECOND, None));
    let join = RosterChange::Join {
        invitation: id(SECOND),
        member: id(LEE),
        public: secret(LEE).public(),
    };
    for (by, change, brings) in [
        (ALEX, cancel(SECOND), true),
        (LEE, join, true),
        (ALEX, role(SAM, Role::Member), true),
        (ALEX, role(ALEX, Role::Member), true),
        (ALEX, remove(KIM), true),
        (ALEX, renew(secret(ALEX + 10).public()), true),
        (ALEX, add(LEE), false),
        (ALEX, invite(THIRD, Some(KIM)), false),
    ] {
        let next = home.key_to_come();
        for (key, right) in [(Some(next), brings), (None, !brings)] {
            let entry = home.next(by, change.clone(), key);
            let signed = sign_rightly(&home.roster, &entry);
            let expected = if right { Ok(()) } else { Err(Refused::Broken) };
            assert_eq!(home.roster.clone().accept(&signed), expected, "{change:?}");
        }
    }
    // Made a manager, someone gets no key that they lack.
    let promotes = role(SAM, Role::Manager);
    let home = Home::of_three();
    assert!(home.try_write(ALEX, promotes.clone()).is_ok());
    let entry = home.next(ALEX, promotes, Some(home.key_to_come()));
    let with_a_key = sign_rightly(&home.roster, &entry);
    assert_eq!(
        home.roster.clone().accept(&with_a_key),
        Err(Refused::Broken)
    );
}

#[test]
fn what_closes_nothing_is_what_a_limit_counts() {
    let join = RosterChange::Join {
        invitation: id(FIRST),
        member: id(LEE),
        public: secret(LEE).public(),
    };
    let household = Some(Counted::ForTheHousehold);
    for (change, counted) in [
        (add(LEE), household),
        (invite(FIRST, None), household),
        (role(SAM, Role::Manager), household),
        (renew(secret(LEE).public()), Some(Counted::ForTheAuthor)),
        (cancel(FIRST), None),
        (join, None),
        (role(SAM, Role::Member), None),
        (remove(SAM), None),
    ] {
        assert_eq!(change.counted(), counted, "{change:?}");
    }
}

#[test]
fn a_removal_without_a_new_key_is_refused() {
    let mut home = Home::new();
    home.does(ALEX, add(KIM));
    home.does(ALEX, add(SAM));
    home.does(ALEX, remove(KIM));
    let false_key = |number, of: u32| KeyNotice {
        number,
        fingerprint: key(of).fingerprint(),
    };
    let keys = [
        None,
        // The present one, an earlier one, and those under the next number.
        Some(notice(key(2))),
        Some(notice(key(1))),
        Some(false_key(3, 2)),
        Some(false_key(3, 1)),
        // Not the next number.
        Some(false_key(0, 3)),
        Some(false_key(2, 3)),
        Some(false_key(4, 3)),
        Some(false_key(u32::MAX, 3)),
    ];

    for change in [remove(SAM), renew(secret(LEE).public())] {
        let mut entry = home.next(ALEX, change, Some(key(3)));
        let good = sign_rightly(&home.roster, &entry);
        assert_eq!(home.roster.clone().accept(&good), Ok(()));
        for key in keys {
            entry.key = key;
            let signed = sign_rightly(&home.roster, &entry);
            home.refuses(&signed, Refused::Broken, &format!("{key:?}"));
        }
    }
}

#[test]
fn a_device_refuses_a_list_shorter_than_the_one_it_knows() {
    let whole = &HISTORY.roster;

    for number in 1..=whole.number() {
        let earlier = before(number + 1).roster;
        assert!(whole.continues(&earlier), "{number}");
        assert_eq!(earlier.continues(whole), number == whole.number());
    }
    // As long, or longer, but not the same.
    let mut other = before(10);
    other.does(SAM, add(LEE));
    assert!(!other.roster.continues(whole));
    other.does(SAM, invite(24, None));
    assert!(!other.roster.continues(whole));
}

#[test]
fn a_list_without_an_entry_that_is_known_is_refused() {
    let entries = &HISTORY.entries;
    let whole = &HISTORY.roster;
    // Someone was removed with the last entry. The server shows a new device what
    // was before, and nothing in it is false.
    let shorter = &entries[..entries.len() - 1];
    let read = |entries: &[SignedEntry], since| Roster::read(entries, &whole.anchor(), &since);
    assert_eq!(read(shorter, whole.place()), Err(Refused::OtherList));
    assert_eq!(read(entries, whole.place()).as_ref(), Ok(whole));

    // Any earlier one will do, by its number and its fingerprint.
    for number in 1..whole.number() {
        let since = before(number + 1).roster.place();
        assert_eq!(since.number, number);
        assert!(read(entries, since).is_ok());
        let other = Place {
            number: number + 1,
            ..since
        };
        assert_eq!(read(entries, other), Err(Refused::OtherList));
    }
    for number in [0, u32::MAX] {
        let nowhere = Place {
            number,
            ..whole.place()
        };
        assert_eq!(read(entries, nowhere), Err(Refused::OtherList));
    }
    // As long, but another change came last.
    let mut other = before(whole.number());
    other.does(SAM, add(LEE));
    assert_eq!(read(&other.entries, whole.place()), Err(Refused::OtherList));
}

#[test]
fn numbers_do_not_run_over() {
    let mut home = Home::of_three();
    let add_lee = home.try_write(ALEX, add(LEE)).unwrap();
    home.roster.number = u32::MAX;
    assert_eq!(home.try_write(ALEX, add(LEE)), Err(Refused::Broken));
    home.refuses(&add_lee, Refused::Broken, "after the last number");
    for number in [0, 1, u32::MAX] {
        let mut entry = add_lee.read().unwrap();
        entry.number = number;
        let signed = sign_rightly(&home.roster, &entry);
        home.refuses(&signed, Refused::Broken, "after the last number");
    }

    let mut home = Home::of_three();
    home.roster.notices[0].number = u32::MAX;
    home.roster.notices.truncate(1);
    let written = home
        .roster
        .write(id(ALEX), remove(KIM), Some(key(2)), secret(ALEX));
    assert_eq!(written, Err(Refused::Broken));
    for number in [0, 1, u32::MAX] {
        let mut entry = home.next(ALEX, remove(KIM), Some(key(2)));
        entry.key.as_mut().unwrap().number = number;
        let signed = sign_rightly(&home.roster, &entry);
        home.refuses(&signed, Refused::Broken, "after the last key");
    }
}

/// `entry` with one thing changed, and what it is then refused for.
fn but(entry: &Entry, why: Refused, change: impl FnOnce(&mut Entry)) -> (Entry, Refused) {
    let mut other = entry.clone();
    change(&mut other);
    assert_ne!(&other, entry);
    (other, why)
}

/// Every field of the entry with values that must not pass. What belongs to one
/// kind of change comes from `false_changes`.
fn false_entries(entry: &Entry) -> Vec<(Entry, Refused)> {
    let broken = Refused::Broken;
    let out_of_date = Refused::OutOfDate;
    // Whoever announces their keys is who they say they are, or nonsense.
    let own_keys = matches!(
        entry.change,
        RosterChange::Found { .. } | RosterChange::Join { .. }
    );
    let or_broken = |why| if own_keys { broken } else { why };
    let founding = matches!(entry.change, RosterChange::Found { .. });
    let place = if founding { broken } else { out_of_date };
    let mut others = vec![
        but(entry, place, |e| e.number += 1),
        but(entry, place, |e| e.number -= 1),
        but(entry, place, |e| e.number = u32::MAX),
        but(entry, place, |e| e.previous[31] ^= 1),
        but(entry, broken, |e| e.household = id(0)),
        but(entry, or_broken(NOT_A_MEMBER), |e| e.by = id(NOBODY)),
        but(entry, or_broken(NOT_A_MEMBER), |e| e.by = id(0)),
    ];
    if !founding {
        // Another first entry may name another household: the anchor tells.
        others.push(but(entry, broken, |e| e.household = id(HOUSEHOLD + 1)));
    }
    match entry.key {
        None => others.push(but(entry, broken, |e| e.key = Some(notice(key(2))))),
        Some(_) => {
            let number = |e: &mut Entry, by: i32| {
                let key = e.key.as_mut().unwrap();
                key.number = key.number.checked_add_signed(by).unwrap();
            };
            others.push(but(entry, broken, |e| e.key = None));
            others.push(but(entry, broken, |e| number(e, 1)));
            others.push(but(entry, broken, |e| number(e, -1)));
        }
    }
    if let (Some(_), false) = (entry.key, founding) {
        others.push(but(entry, broken, |e| {
            e.key.as_mut().unwrap().fingerprint = key(1).fingerprint();
        }));
    }
    others.extend(false_changes(entry));
    others
}

/// The fields of the change itself, for the entries of the history.
fn false_changes(entry: &Entry) -> Vec<(Entry, Refused)> {
    use RosterChange::*;
    let broken = Refused::Broken;
    let not_allowed = Refused::NotAllowed;
    let to = |change: RosterChange, why| but(entry, why, |e| e.change = change);
    // Both halves of the founder's keys, one at a time.
    let taken = |public: &Public| {
        let alex = secret(ALEX).public();
        [halves(public, &alex), halves(&alex, public)]
    };
    match entry.change.clone() {
        Found { member, public } => vec![
            to(
                Found {
                    member: id(SAM),
                    public: public.clone(),
                },
                broken,
            ),
            but(entry, broken, |e| {
                e.by = id(0);
                e.change = Found {
                    member: id(0),
                    public,
                };
            }),
            // Nothing else comes first.
            to(Add { member }, broken),
        ],
        Add { .. } => vec![
            to(add(0), broken),
            to(add(ALEX), broken),
            // Not a second founding either.
            to(
                Found {
                    member: id(KIM),
                    public: secret(KIM).public(),
                },
                broken,
            ),
        ],
        Invite {
            invitation,
            to: whom,
            public,
            expires_at,
        } => {
            let named = |invitation| Invite {
                invitation,
                to: whom,
                public: public.clone(),
                expires_at,
            };
            let for_member = |whom| Invite {
                invitation,
                to: Some(id(whom)),
                public: public.clone(),
                expires_at,
            };
            let mut others = vec![
                to(named(id(0)), broken),
                to(named(id(ALEX)), broken),
                to(named(id(KIM)), broken),
                to(for_member(NOBODY), not_allowed(Refusal::UnknownMember)),
                to(for_member(ALEX), not_allowed(Refusal::HasLogin)),
            ];
            if entry.number > 3 {
                others.push(to(named(id(FIRST)), broken));
            }
            for public in taken(&public) {
                let change = Invite {
                    invitation,
                    to: whom,
                    public,
                    expires_at,
                };
                others.push(to(change, broken));
            }
            others
        }
        CancelInvitation { .. } => vec![
            to(cancel(0), broken),
            to(cancel(29), broken),
            // Used already.
            to(cancel(FIRST), broken),
        ],
        Join {
            invitation,
            member,
            public,
        } => {
            let join = |invitation, member, public: &Public| Join {
                invitation,
                member,
                public: public.clone(),
            };
            let mut others = vec![
                to(join(id(0), member, &public), NOT_A_MEMBER),
                to(join(id(29), member, &public), NOT_A_MEMBER),
                to(join(invitation, id(LEE), &public), broken),
            ];
            // Consistent, but not a new identifier.
            for used in [0, ALEX, KIM, FIRST] {
                others.push(but(entry, broken, |e| {
                    e.by = id(used);
                    e.change = join(invitation, id(used), &public);
                }));
            }
            for public in taken(&public) {
                others.push(to(join(invitation, member, &public), broken));
            }
            others
        }
        ChangeRole { .. } => vec![
            to(
                role(NOBODY, Role::Manager),
                not_allowed(Refusal::UnknownMember),
            ),
            to(role(KIM, Role::Manager), NO_LOGIN),
            to(role(ALEX, Role::Member), not_allowed(Refusal::LastManager)),
        ],
        Remove { .. } => vec![
            to(remove(NOBODY), not_allowed(Refusal::UnknownMember)),
            // The author.
            to(remove(SAM), broken),
        ],
        RenewKeys { public } => taken(&public)
            .into_iter()
            .chain([secret(ALEX).public(), secret(SAM).public()])
            .map(|public| to(renew(public), broken))
            .collect(),
    }
}

#[test]
fn a_false_value_in_any_field_is_refused_though_signed_rightly() {
    for (number, signed) in (1..).zip(&HISTORY.entries) {
        let entry = signed.read().unwrap();
        for (place, (other, why)) in false_entries(&entry).into_iter().enumerate() {
            let what = format!("entry {number}, case {place}: {other:?}");
            if number == 1 {
                let nobody = &HISTORY.roster;
                let signed = sign_rightly(nobody, &other);
                let read = read(std::slice::from_ref(&signed), &anchor_of(&signed));
                assert_eq!(read, Err(why), "{what}");
            } else {
                let mut home = before(number);
                let signed = sign_rightly(&home.roster, &other);
                home.refuses(&signed, why, &what);
            }
        }
    }
}

#[test]
fn the_server_reads_its_own_list_without_the_signatures() {
    let entries = &HISTORY.entries;
    assert_eq!(Roster::from_checked(entries).unwrap(), HISTORY.roster);
    assert_eq!(Roster::from_checked(&[]), Err(Refused::Broken));

    // They are not looked at, which is why no device may use this.
    let stranger = secret(NOBODY).signing().sign(SIGN_PURPOSE, b"");
    let unsigned: Vec<_> = entries
        .iter()
        .map(|signed| SignedEntry {
            signature: stranger.clone(),
            second: signed.second.as_ref().map(|_| stranger.clone()),
            ..signed.clone()
        })
        .collect();
    let roster = Roster::from_checked(&unsigned).unwrap();
    assert_eq!(roster, HISTORY.roster);
    assert!(read(&unsigned, &roster.anchor()).is_err());
}

#[test]
fn without_the_signatures_every_other_rule_holds() {
    for (place, signed) in HISTORY.entries.iter().enumerate() {
        let with_last = |last: SignedEntry| {
            let mut entries = HISTORY.entries[..place].to_vec();
            entries.push(last);
            Roster::from_checked(&entries).map(|_| ())
        };
        for (other, why) in false_entries(&signed.read().unwrap()) {
            let other_one = SignedEntry {
                entry: other.to_bytes(),
                ..signed.clone()
            };
            // Another kind of change may need another number of signatures.
            let same_kind = std::mem::discriminant(&other.change)
                == std::mem::discriminant(&signed.read().unwrap().change);
            let why = if same_kind { why } else { Refused::Broken };
            assert_eq!(with_last(other_one), Err(why), "{other:?}");
        }
        let second = match signed.second {
            Some(_) => None,
            None => Some(signed.signature.clone()),
        };
        let miscounted = SignedEntry {
            second,
            ..signed.clone()
        };
        assert_eq!(with_last(miscounted), Err(Refused::Broken));
    }
}

#[test]
fn an_entry_has_one_form_only() {
    for (number, signed) in (1..).zip(&HISTORY.entries) {
        let entry = signed.read().unwrap();
        let mut home = if number == 1 {
            Home::new()
        } else {
            before(number)
        };
        let mut refuses = |bytes: Vec<u8>, why: Refused, what: &str| {
            let (by, second) = right_signers(&home.roster, &entry);
            let other = sign_bytes(bytes, by, second);
            assert_eq!(other.read(), Err(why), "{what}, entry {number}");
            if number == 1 {
                let read = read(std::slice::from_ref(&other), &anchor_of(&other));
                assert_eq!(read, Err(why), "{what}");
            } else {
                home.refuses(&other, why, what);
            }
        };
        let good = &signed.entry;

        // A newer format is told from damage, whatever follows.
        for (format, why) in [
            (0, Refused::Broken),
            (2, Refused::TooNew),
            (255, Refused::TooNew),
        ] {
            let mut other = good.clone();
            other[0] = format;
            refuses(other, why, "another format");
        }
        refuses(vec![2; 10_000], Refused::TooNew, "a long newer one");
        refuses([&good[..], &[0]].concat(), Refused::Broken, "a byte more");
        let too_long = [&good[..], &[0; 4096]].concat();
        refuses(too_long, Refused::Broken, "far too long");
        // The number, after the format and the household, in two bytes for one.
        let mut longer = good.clone();
        assert_eq!(u32::from(longer[17]), number);
        longer.splice(17..18, [good[17] | 0x80, 0]);
        refuses(longer, Refused::Broken, "a number written longer");
        // The kind of change, after the number, the previous entry and the author.
        let mut unknown = good.clone();
        assert!(unknown[66] < 8);
        unknown[66] = 8;
        refuses(unknown, Refused::Broken, "an unknown change");
    }
}

#[test]
fn an_entry_cut_anywhere_is_refused() {
    for (number, signed) in (1..).zip(&HISTORY.entries) {
        let mut roster = (number > 1).then(|| before(number).roster);
        for length in 0..signed.entry.len() {
            let cut = SignedEntry {
                entry: signed.entry[..length].to_vec(),
                ..signed.clone()
            };
            let answer = match &mut roster {
                Some(roster) => roster.accept(&cut),
                None => read(std::slice::from_ref(&cut), &anchor_of(&cut)).map(|_| ()),
            };
            assert_eq!(answer, Err(Refused::Broken), "{length} bytes of {number}");
        }
    }
}

#[test]
fn random_bytes_are_refused() {
    let mut rng = NotRandom::default();
    let home = &*HISTORY;
    let mut roster = home.roster.clone();
    let good = home.entries.last().unwrap();
    let start = home.next(SAM, add(LEE), None).to_bytes();

    for round in 0..3000 {
        let mut bytes = vec![0; usize::try_from(rng.next_u32() % 5000).unwrap()];
        rng.fill_bytes(&mut bytes);
        // A third is anything, a third has the format, and a third also begins as
        // the next entry would, up to its change.
        match round % 3 {
            0 => {}
            1 => bytes.insert(0, FORMAT),
            _ => {
                bytes.truncate(100);
                // A kind of change that exists, most of the time.
                bytes.iter_mut().take(1).for_each(|kind| *kind %= 9);
                bytes.splice(0..0, start[..66].iter().copied());
            }
        }
        let signed = SignedEntry {
            entry: bytes,
            ..good.clone()
        };
        assert!(roster.accept(&signed).is_err());
        assert!(read(std::slice::from_ref(&signed), &anchor_of(&signed)).is_err());
    }
    assert_eq!(roster, home.roster);
}

/// The bytes of a stored list, in a form of these tests alone.
type Stored = Vec<(Vec<u8>, Signature, Option<Signature>)>;

fn stored(entries: &[SignedEntry]) -> Vec<u8> {
    let entries = entries.iter().cloned();
    let parts: Stored = entries
        .map(|one| (one.entry, one.signature, one.second))
        .collect();
    postcard::to_allocvec(&parts).unwrap()
}

#[test]
fn stored_forms_still_open() {
    // Every change that is allowed, made with fixed secrets. A change of the form or
    // of the rules that no longer takes them would lose every household.
    let bytes: &[u8] = include_bytes!("stored/list.bin");
    let parts: Stored = postcard::from_bytes(bytes).unwrap();
    let entries: Vec<SignedEntry> = parts
        .into_iter()
        .map(|(entry, signature, second)| SignedEntry {
            entry,
            signature,
            second,
        })
        .collect();
    let anchor = anchor_of(&entries[0]);
    let written: String = anchor.0.map(|byte| format!("{byte:02x}")).concat();
    assert_eq!(written, STORED_ANCHOR);

    let roster = read(&entries, &anchor).unwrap();

    assert_eq!(roster.people(), [person(SAM, Role::Manager, true)]);
    let kinds = entries.iter().map(|signed| {
        let entry = signed.read().unwrap();
        // The place of the kind in the form.
        entry.to_bytes()[66]
    });
    assert_eq!(kinds.collect::<Vec<_>>(), KINDS);
    // What is made again from the same secrets must be what was stored.
    assert_eq!(roster, ALLOWED.roster);
    assert!(stored(&ALLOWED.entries) == bytes);
}

/// The kinds of the stored changes: founding, adding, inviting, cancelling, joining,
/// roles, removing and other keys, from 0 to 7.
const KINDS: [u8; 21] = [
    0, 1, 1, 2, 4, 2, 2, 4, 5, 5, 5, 5, 7, 7, 2, 3, 2, 6, 5, 6, 6,
];
const STORED_ANCHOR: &str = "4d2018784b1572b963f145a29e4184bd0271077755c10e3fcbff8a3cf169055b";
