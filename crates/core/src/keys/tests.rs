//! The tests of `keys`.

use super::*;
use crate::crypto::test_random::NotRandom;
use crate::crypto::{ReceivingPublic, fingerprint, open, seal};

const PURPOSE: &str = "ritournelle/v1/test";

fn id(byte: u8) -> Id {
    Id::from_bytes([byte; 16])
}

const HOUSEHOLD: u8 = 1;
const SAM: u8 = 2;
const ALEX: u8 = 3;

fn member(byte: u8) -> MemberSecret {
    MemberSecret::from_slice(&[byte; 32]).unwrap()
}

fn link(byte: u8) -> LinkSecret {
    LinkSecret::from_slice(&[byte; 32]).unwrap()
}

/// A key with a chosen number, which only tests can make.
fn numbered(number: u32) -> HouseholdKey {
    HouseholdKey {
        number,
        secret: Secret::from_bytes([9; 32]),
    }
}

fn notice(key: &HouseholdKey) -> KeyNotice {
    KeyNotice {
        number: key.number(),
        fingerprint: key.fingerprint(),
    }
}

/// The key right after this one, and this one sealed with it.
fn next(key: &HouseholdKey, rng: &mut NotRandom) -> (HouseholdKey, Older) {
    let next = HouseholdKey {
        number: key.number + 1,
        secret: Secret::random(rng),
    };
    let older = key.seal_with(&next, id(HOUSEHOLD), rng);
    (next, older)
}

/// The keys from the first to number `last`, and each older one sealed.
fn keys(last: u32, rng: &mut NotRandom) -> (Vec<HouseholdKey>, Vec<Older>) {
    let mut keys = vec![HouseholdKey::first(rng)];
    let mut older = Vec::new();
    for _ in 1..last {
        let (next, old) = next(keys.last().unwrap(), rng);
        keys.push(next);
        older.push(old);
    }
    (keys, older)
}

/// The household, the number and the number that sealed it.
fn older_about_of(household: Id, number: u32, with: u32) -> Vec<u8> {
    let numbers = [number.to_be_bytes(), with.to_be_bytes()].concat();
    [&household.as_bytes()[..], &numbers].concat()
}

fn lock(key: &HouseholdKey, holder: u8, to: &Public, rng: &mut NotRandom) -> Vec<u8> {
    key.lock_for(id(HOUSEHOLD), id(holder), to, rng).unwrap()
}

fn unlock_as(
    holder: u8,
    with: &MemberSecret,
    locked: &[u8],
    expected: &KeyNotice,
) -> Result<HouseholdKey, Unreadable> {
    HouseholdKey::unlock(
        id(HOUSEHOLD),
        id(holder),
        with.receiving(),
        locked,
        expected,
    )
}

fn content(key: &HouseholdKey, rng: &mut NotRandom) -> Vec<u8> {
    seal(&key.secret, PURPOSE, b"", &key.number.to_be_bytes(), rng)
}

fn reads(key: &HouseholdKey, sealed: &[u8]) -> bool {
    open(&key.secret, PURPOSE, b"", sealed).is_ok()
}

/// What the signed list says of each of these keys.
fn notices(keys: &[HouseholdKey]) -> Vec<KeyNotice> {
    keys.iter().map(notice).collect()
}

/// The ring of someone who got the newest of these keys alone, with the older ones
/// as given.
fn ring(keys: &[HouseholdKey], older: &[Older]) -> Result<KeyRing, Unreadable> {
    let newest = keys.last().unwrap().copy();
    KeyRing::open(id(HOUSEHOLD), vec![newest], older, &notices(keys))
}

/// The ring of someone who got these numbers.
fn ring_of(own: &[u32], keys: &[HouseholdKey], older: &[Older]) -> KeyRing {
    let own = own.iter().map(|number| {
        let mut keys = keys.iter();
        keys.find(|key| key.number == *number).unwrap().copy()
    });
    KeyRing::open(id(HOUSEHOLD), own.collect(), older, &notices(keys)).unwrap()
}

#[test]
fn a_member_with_the_newest_key_reads_everything() {
    let mut rng = NotRandom::default();
    let (keys, mut older) = keys(4, &mut rng);
    let sealed: Vec<_> = keys.iter().map(|key| content(key, &mut rng)).collect();
    let sam = member(SAM);
    let locked = lock(&keys[3], SAM, &sam.public(), &mut rng);

    let newest = unlock_as(SAM, &sam, &locked, &notice(&keys[3])).unwrap();
    // The server may give the older keys in any order.
    older.swap(0, 2);
    let ring = KeyRing::open(id(HOUSEHOLD), vec![newest], &older, &notices(&keys)).unwrap();

    assert_eq!(ring.newest().number(), 4);
    for (number, sealed) in (1..).zip(&sealed) {
        let key = ring.get(number).unwrap();
        assert_eq!(key.number(), number);
        assert!(reads(key, sealed), "key {number}");
    }
    for number in [0, 5, u32::MAX] {
        assert!(ring.get(number).is_none(), "key {number}");
    }
}

#[test]
fn a_removed_member_reads_old_content_and_nothing_new() {
    let mut rng = NotRandom::default();
    let (old_keys, mut older) = keys(2, &mut rng);
    let old_content: Vec<_> = old_keys.iter().map(|k| content(k, &mut rng)).collect();
    let (sam, alex) = (member(SAM), member(ALEX));
    // Alex is removed: a third key, for Sam only.
    let (third, second_sealed) = next(&old_keys[1], &mut rng);
    older.push(second_sealed);
    let locked = lock(&third, SAM, &sam.public(), &mut rng);
    let new_content = content(&third, &mut rng);

    let mut announced = notices(&old_keys);
    announced.push(notice(&third));
    let ring = ring(&old_keys, &older[..1]).unwrap();
    for (number, sealed) in (1..).zip(&old_content) {
        assert!(reads(ring.get(number).unwrap(), sealed));
    }
    for number in 1..=2 {
        assert!(!reads(ring.get(number).unwrap(), &new_content));
    }
    for holder in [SAM, ALEX] {
        let unlocked = unlock_as(holder, &alex, &locked, &notice(&third));
        assert!(unlocked.is_err());
    }
    // Nor do the older keys that the server holds lead forward: the second is
    // sealed with the third, and no key that Alex has opens it.
    for number in 1..=2 {
        let key = &ring.get(number).unwrap().secret;
        let about = older_about_of(id(HOUSEHOLD), 2, 3);
        let opened = open(key, OLDER_PURPOSE, &about, &older[1].sealed);
        assert!(opened.is_err(), "key {number}");
    }
    let second = vec![ring.newest().copy()];
    let still = KeyRing::open(id(HOUSEHOLD), second, &older, &announced).unwrap();
    assert_eq!(still.missing(), [3]);
    assert!(still.present().is_none());
}

#[test]
fn a_key_for_one_member_or_household_does_not_open_for_another() {
    let mut rng = NotRandom::default();
    let key = HouseholdKey::first(&mut rng);
    let (sam, alex) = (member(SAM), member(ALEX));
    let locked = lock(&key, SAM, &sam.public(), &mut rng);
    let expected = notice(&key);
    let unlock = |household, holder, with: &MemberSecret, expected: &KeyNotice| {
        HouseholdKey::unlock(
            id(household),
            id(holder),
            with.receiving(),
            &locked,
            expected,
        )
    };

    assert!(unlock(HOUSEHOLD, SAM, &sam, &expected).is_ok());
    assert!(unlock(HOUSEHOLD, SAM, &alex, &expected).is_err());
    assert!(unlock(HOUSEHOLD, ALEX, &sam, &expected).is_err());
    assert!(unlock(9, SAM, &sam, &expected).is_err());
    // Nor as a key with another number.
    for number in [0, 2, u32::MAX] {
        let other = KeyNotice { number, ..expected };
        assert!(unlock(HOUSEHOLD, SAM, &sam, &other).is_err());
    }
}

#[test]
fn a_key_that_the_list_does_not_announce_is_refused() {
    let mut rng = NotRandom::default();
    let real = HouseholdKey::first(&mut rng);
    let made_by_the_server = HouseholdKey::first(&mut rng);
    let sam = member(SAM);
    let locked = lock(&made_by_the_server, SAM, &sam.public(), &mut rng);

    assert!(unlock_as(SAM, &sam, &locked, &notice(&made_by_the_server)).is_ok());
    assert!(unlock_as(SAM, &sam, &locked, &notice(&real)).is_err());
}

#[test]
fn nothing_is_locked_under_the_number_zero() {
    let mut rng = NotRandom::default();
    let key = numbered(0);
    let sam = member(SAM);
    let locked = lock(&key, SAM, &sam.public(), &mut rng);

    assert!(unlock_as(SAM, &sam, &locked, &notice(&key)).is_err());
}

/// The numbers that a device lacks which gets the newest of these keys and the
/// older ones as given. Every key that it has must be the right one.
fn missing(keys: &[HouseholdKey], older: &[Older], notices: &[KeyNotice]) -> Vec<u32> {
    let newest = vec![keys.last().unwrap().copy()];
    let ring = KeyRing::open(id(HOUSEHOLD), newest, older, notices).unwrap();
    for key in keys {
        if let Some(opened) = ring.get(key.number) {
            assert_eq!(notice(opened), notice(key));
        } else {
            assert!(ring.missing().contains(&key.number));
        }
    }
    ring.missing()
}

#[test]
fn a_missing_or_swapped_older_key_leaves_a_gap() {
    let (keys, older) = keys(4, &mut NotRandom::default());
    let missing = |older: &[Older]| missing(&keys, older, &notices(&keys));
    let as_number = |place: usize, number| Older {
        number,
        ..older[place].clone()
    };
    let [one, two, three] = [0, 1, 2].map(|place| older[place].clone());
    let none: [u32; 0] = [];

    assert_eq!(missing(&older), none);
    // Without a key, those before it are not reached either.
    assert_eq!(missing(&[]), [1, 2, 3]);
    assert_eq!(missing(&[two.clone(), three.clone()]), [1]);
    assert_eq!(missing(&[one.clone(), three.clone()]), [1, 2]);
    assert_eq!(missing(&[one.clone(), two.clone()]), [1, 2, 3]);
    // Repeats and too many.
    let twice = [&older[..], &older[..]].concat();
    assert_eq!(missing(&twice), none);
    // Numbers that do not fit.
    for number in [0, 2, 3, 4, 5, u32::MAX] {
        let false_one = as_number(0, number);
        assert_eq!(missing(&[false_one, two.clone(), three.clone()]), [1]);
        let sealed_with = Older {
            sealed_with: if number == 2 { 1 } else { number },
            ..one.clone()
        };
        assert_eq!(missing(&[sealed_with, two.clone(), three.clone()]), [1]);
    }
    // Each under the number of the other.
    let swapped = [as_number(0, 2), as_number(1, 1), three.clone()];
    assert_eq!(missing(&swapped), [1, 2]);
    // Changed or cut bytes. The good one after them is still found.
    for sealed in [vec![], vec![1], two.sealed[..72].to_vec()] {
        let cut = Older {
            sealed,
            ..two.clone()
        };
        assert_eq!(missing(&[one.clone(), cut.clone(), three.clone()]), [1, 2]);
        let with_both = [cut, one.clone(), two.clone(), three.clone()];
        assert_eq!(missing(&with_both), none);
    }
}

/// The numbers of the older keys that come with the next key of this ring.
fn sealed_by_next(ring: &KeyRing) -> Vec<u32> {
    let mut rng = NotRandom::default();
    let (next, older) = ring.next(id(HOUSEHOLD), &mut rng).unwrap();
    assert!(older.iter().all(|one| one.sealed_with == next.number));
    older.iter().map(|one| one.number).collect()
}

#[test]
fn a_new_key_is_made_without_the_one_before() {
    // Whoever made the second gave the holder of the first nothing of use.
    let mut rng = NotRandom::default();
    let first = HouseholdKey::first(&mut rng);
    let (second, _) = next(&first, &mut rng);
    let mut keys = vec![first, second];
    let ring = ring_of(&[1], &keys, &[]);
    assert!(ring.present().is_none());
    assert_eq!((ring.newest().number(), ring.missing()), (1, vec![2]));

    let (third, older) = ring.next(id(HOUSEHOLD), &mut rng).unwrap();

    assert_eq!((third.number(), older.len()), (3, 1));
    assert_eq!((older[0].number, older[0].sealed_with), (1, 3));
    assert_ne!(third.fingerprint(), keys[1].fingerprint());
    keys.push(third);
    assert_eq!(missing(&keys, &older, &notices(&keys)), [2]);
}

#[test]
fn a_new_key_seals_as_few_older_ones_as_lead_to_all() {
    let (keys, older) = keys(4, &mut NotRandom::default());
    let [one, two, three] = [0, 1, 2].map(|place| older[place].clone());
    let false_two = Older {
        sealed: vec![1; two.sealed.len()],
        ..two.clone()
    };
    let sealed = |own: &[u32], older: &[Older]| sealed_by_next(&ring_of(own, &keys, older));

    // Where every link is right, the newest is enough, whatever else one got.
    assert_eq!(sealed(&[4], &older), [4]);
    assert_eq!(sealed(&[1, 2, 3, 4], &older), [4]);
    // One more after each false or missing link.
    let with_false = [one.clone(), false_two, three.clone()];
    assert_eq!(sealed(&[1, 2, 3, 4], &with_false), [4, 2]);
    assert_eq!(sealed(&[4, 1], &with_false), [4, 1]);
    assert_eq!(sealed(&[1, 2, 3, 4], &[one]), [4, 3, 2]);
    assert_eq!(sealed(&[1, 2, 3, 4], &[]), [4, 3, 2, 1]);
    // Nothing that one does not have, and never the same twice.
    assert_eq!(sealed(&[4], &with_false), [4]);
    assert_eq!(sealed(&[1, 3], &[two.clone(), two]), [3, 1]);
}

/// Eve twice brings a good new key that leads nowhere. Whoever comes after an honest
/// change still reads everything.
#[test]
fn false_links_are_mended_by_whoever_makes_the_next_key() {
    let mut rng = NotRandom::default();
    let mut keys = vec![HouseholdKey::first(&mut rng)];
    let mut older: Vec<Older> = Vec::new();
    let mut brings = |keys: &mut Vec<HouseholdKey>, own: &[u32], honest: bool| {
        let (next, mut with) = ring_of(own, keys, &older)
            .next(id(HOUSEHOLD), &mut rng)
            .unwrap();
        if !honest {
            with.iter_mut().for_each(|one| one.sealed.fill(1));
        }
        let numbers: Vec<u32> = with.iter().map(|one| one.number).collect();
        keys.push(next);
        older.extend(with);
        numbers
    };

    brings(&mut keys, &[1], false);
    // Alex got a lock of every key so far.
    assert_eq!(brings(&mut keys, &[1, 2], true), [2, 1]);
    brings(&mut keys, &[1, 2, 3], false);
    // Someone joins, who got key 4 alone.
    assert_eq!(brings(&mut keys, &[4], true), [4]);
    assert_eq!(brings(&mut keys, &[1, 2, 3, 4, 5], true), [5, 3]);

    assert_eq!(missing(&keys, &older, &notices(&keys)), [0; 0]);
}

/// Sixty keys, and nothing that leads from one to another. A change must still fit into
/// what the server takes.
#[test]
fn what_does_not_fit_into_one_change_comes_with_the_next() {
    let mut rng = NotRandom::default();
    let (mut keys, _) = keys(60, &mut rng);
    let all: Vec<u32> = (1..=60).collect();
    let mut older = Vec::new();
    let mut brings = |own: &[u32], older: &mut Vec<Older>| {
        let (next, with) = ring_of(own, &keys, older)
            .next(id(HOUSEHOLD), &mut rng)
            .unwrap();
        let numbers: Vec<u32> = with.iter().map(|one| one.number).collect();
        keys.push(next);
        older.extend(with);
        numbers
    };

    let first = brings(&all, &mut older);
    assert_eq!(first, (11..=60).rev().collect::<Vec<_>>());
    let with_61: Vec<u32> = (1..=61).collect();
    let second = brings(&with_61, &mut older);
    assert_eq!(second, [&[61][..], &first_ten()].concat());

    assert_eq!(missing(&keys, &older, &notices(&keys)), [0; 0]);
}

fn first_ten() -> Vec<u32> {
    (1..=10).rev().collect()
}

/// The same without a new key, by who has them.
#[test]
fn what_does_not_fit_is_mended_in_several_steps() {
    let mut rng = NotRandom::default();
    let (keys, _) = keys(61, &mut rng);
    let all: Vec<u32> = (1..=61).collect();
    let mut older = Vec::new();
    for expected in [50, 10, 0] {
        let mended = ring_of(&all, &keys, &older).mend(id(HOUSEHOLD), &mut rng);
        assert_eq!(mended.len(), expected);
        older.extend(mended);
    }

    assert_eq!(missing(&keys, &older, &notices(&keys)), [0; 0]);
}

#[test]
fn a_ring_takes_every_key_that_is_right_and_no_other() {
    let mut rng = NotRandom::default();
    let (keys, _) = keys(3, &mut rng);
    let other = || HouseholdKey {
        number: 2,
        secret: Secret::from_bytes([7; 32]),
    };
    let open = |own: Vec<HouseholdKey>| KeyRing::open(id(HOUSEHOLD), own, &[], &notices(&keys));

    let both = open(vec![keys[0].copy(), other(), keys[2].copy()]).unwrap();
    assert_eq!(both.missing(), [2]);
    assert_eq!(both.newest().number(), 3);
    // Without any there is nothing to go on from.
    assert!(open(vec![]).is_err());
    assert!(open(vec![other(), numbered(0), numbered(4)]).is_err());
}

/// A removed member who held key 3 seals keys of their own for 1 and 2, and a
/// dishonest server gives them in place of the real ones, or before them.
#[test]
fn older_keys_that_the_list_does_not_announce_are_not_taken() {
    let mut rng = NotRandom::default();
    let (real, older) = keys(4, &mut rng);
    let false_key = |number, rng: &mut NotRandom| HouseholdKey {
        number,
        secret: Secret::random(rng),
    };
    let (false_one, false_two) = (false_key(1, &mut rng), false_key(2, &mut rng));
    let mut seal_with = |with: &HouseholdKey, old: &HouseholdKey| {
        let about = older_about_of(id(HOUSEHOLD), old.number, with.number);
        let secret = old.secret.expose();
        Older {
            number: old.number,
            sealed_with: with.number,
            sealed: seal(&with.secret, OLDER_PURPOSE, &about, secret, &mut rng),
        }
    };
    let two_by_third = seal_with(&real[2], &false_two);
    let one_by_false_two = seal_with(&false_two, &false_one);
    let one_by_real_two = seal_with(&real[1], &false_one);
    // `missing` checks that no key is a false one.
    let missing = |older: &[Older]| missing(&real, older, &notices(&real));
    let [one, two, three] = [0, 1, 2].map(|place| older[place].clone());

    let false_ones = [one_by_false_two, two_by_third, one_by_real_two];
    assert_eq!(missing(&[&false_ones[..], &older[2..]].concat()), [1, 2]);
    let with_two = [&false_ones[..], &[three.clone(), two.clone()]].concat();
    assert_eq!(missing(&with_two), [1]);
    let with_all = [&false_ones[..], &[one, two, three]].concat();
    assert_eq!(missing(&with_all), [0; 0]);
}

#[test]
fn a_key_is_found_by_any_way_that_leads_to_it() {
    // Two devices sealed what they had: 1 with 2 and with 3, 2 with 4.
    let mut rng = NotRandom::default();
    let first = HouseholdKey::first(&mut rng);
    let (second, one_by_two) = next(&first, &mut rng);
    let (third, _) = next(&second, &mut rng);
    let one_by_three = first.seal_with(&third, id(HOUSEHOLD), &mut rng);
    let (fourth, _) = next(&third, &mut rng);
    let two_by_four = second.seal_with(&fourth, id(HOUSEHOLD), &mut rng);
    let keys = [first, second, third, fourth];

    let all = [one_by_three, one_by_two, two_by_four];
    assert_eq!(missing(&keys, &all, &notices(&keys)), [3]);
}

#[test]
fn the_present_key_is_the_last_that_the_list_announces() {
    let (keys, older) = keys(3, &mut NotRandom::default());
    let announced = notices(&keys);
    let [one, two, three] = [0, 1, 2].map(|place| announced[place]);
    let opened = |notices: &[KeyNotice]| {
        let ring = KeyRing::open(id(HOUSEHOLD), vec![keys[2].copy()], &older, notices);
        ring.is_ok_and(|ring| ring.present().is_some())
    };
    let other = |notice: KeyNotice| KeyNotice {
        fingerprint: [0; 32],
        ..notice
    };

    assert!(opened(&[one, two, three]));
    // Too few, too many and another order.
    assert!(!opened(&[]));
    assert!(!opened(&[two, three]));
    assert!(!opened(&[one, two]));
    assert!(!opened(&[one, two, three, three]));
    assert!(!opened(&[three, two, one]));
    // Another fingerprint, or the right one under another number.
    assert!(!opened(&[one, two, other(three)]));
    assert!(!opened(&[one, two, KeyNotice { number: 4, ..three }]));
    // Of an older one, it is only that one that is not there.
    assert_eq!(missing(&keys, &older, &[other(one), two, three]), [1]);
    assert_eq!(missing(&keys, &older, &[two, one, three]), [1, 2]);
}

#[test]
fn an_older_key_opens_only_for_its_household_and_numbers() {
    let mut rng = NotRandom::default();
    let (keys, _) = keys(2, &mut rng);
    let announced = notices(&keys);
    let mut sealed_for = |household, number, with| {
        let about = older_about_of(id(household), number, with);
        let secret = keys[0].secret.expose();
        Older {
            number: 1,
            sealed_with: 2,
            sealed: seal(&keys[1].secret, OLDER_PURPOSE, &about, secret, &mut rng),
        }
    };
    let opened = |household, older: Older| {
        let newest = vec![keys[1].copy()];
        let ring = KeyRing::open(id(household), newest, &[older], &announced);
        ring.unwrap().missing().is_empty()
    };

    assert!(opened(HOUSEHOLD, sealed_for(HOUSEHOLD, 1, 2)));
    assert!(!opened(HOUSEHOLD, sealed_for(9, 1, 2)));
    assert!(!opened(HOUSEHOLD, sealed_for(HOUSEHOLD, 2, 2)));
    assert!(!opened(HOUSEHOLD, sealed_for(HOUSEHOLD, 1, 3)));
    // Nor when it is the device that looks at another household.
    assert!(!opened(9, sealed_for(HOUSEHOLD, 1, 2)));
}

#[test]
fn a_new_key_does_not_follow_from_the_present_one() {
    let mut rng = NotRandom::default();
    let present = HouseholdKey::first(&mut rng);

    let (one, _) = next(&present, &mut rng);
    let (other, _) = next(&present, &mut rng);

    assert_ne!(one.fingerprint(), other.fingerprint());
}

#[test]
fn a_number_with_no_next_stops_without_overflow() {
    let mut rng = NotRandom::default();
    let mut ring = ring_of(&[1], &keys(1, &mut rng).0, &[]);

    ring.present.number = u32::MAX;
    assert!(ring.next(id(HOUSEHOLD), &mut rng).is_none());
    ring.present.number = u32::MAX - 1;
    let (next, _) = ring.next(id(HOUSEHOLD), &mut rng).unwrap();
    assert_eq!(next.number(), u32::MAX);
    // Nothing is set aside for the four thousand million keys before it.
    let last = numbered(u32::MAX);
    let announced = [notice(&last)];
    assert!(KeyRing::open(id(HOUSEHOLD), vec![last], &[], &announced).is_err());
}

#[test]
fn nothing_is_locked_to_an_unusable_public_key() {
    let mut rng = NotRandom::default();
    let key = HouseholdKey::first(&mut rng);
    let to = Public {
        receive: ReceivingPublic::from_slice(&[0xff; 1216]).unwrap(),
        ..member(SAM).public()
    };

    let locked = key.lock_for(id(HOUSEHOLD), id(SAM), &to, &mut rng);
    assert_eq!(locked, Err(UnusableKey));
}

#[test]
fn a_link_and_a_member_never_share_keys() {
    let (member, link) = (member(5).public(), link(5).public());

    assert_ne!(member.sign, link.sign);
    assert_ne!(member.receive, link.receive);
}

#[test]
fn a_secret_read_back_from_its_bytes_has_the_same_keys() {
    let mut rng = NotRandom::default();
    let sam = MemberSecret::random(&mut rng);
    let alex = MemberSecret::random(&mut rng);
    let invitation = LinkSecret::random(&mut rng);

    let read = MemberSecret::from_slice(sam.to_bytes()).unwrap();
    assert_eq!(read.public(), sam.public());
    assert_ne!(alex.public(), sam.public());
    let read = LinkSecret::from_slice(invitation.to_bytes()).unwrap();
    assert_eq!(read.public(), invitation.public());
    for wrong in [&[0; 31][..], &[0; 33]] {
        assert!(MemberSecret::from_slice(wrong).is_err());
        assert!(LinkSecret::from_slice(wrong).is_err());
    }
}

#[test]
fn the_public_keys_are_those_of_the_signing_and_receiving_keys() {
    let (sam, invitation) = (member(SAM), link(SAM));

    assert_eq!(sam.public().sign, sam.signing().public());
    assert_eq!(sam.public().receive, sam.receiving().public());
    assert_eq!(invitation.public().sign, invitation.signing().public());
    assert_eq!(invitation.public().receive, invitation.receiving().public());
}

#[test]
fn secret_keys_cannot_be_printed() {
    let (keys, older) = keys(2, &mut NotRandom::default());

    assert_eq!(format!("{:#?}", member(7)), "MemberSecret");
    assert_eq!(format!("{:#?}", link(7)), "LinkSecret");
    assert_eq!(format!("{:#?}", keys[0]), "HouseholdKey");
    assert_eq!(format!("{:#?}", ring(&keys, &older).unwrap()), "KeyRing");
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|place| u8::from_str_radix(&text[place..place + 2], 16).unwrap())
        .collect()
}

#[test]
fn stored_forms_still_open() {
    // Made with fixed secrets and randomness. A change that no longer reads
    // them would lose what households stored.
    let older = Older {
        number: 1,
        sealed_with: 2,
        sealed: unhex(STORED_OLDER),
    };
    let lock_bytes: &[u8] = include_bytes!("stored/locked.bin");
    let announced = KeyNotice {
        number: 2,
        fingerprint: unhex(STORED_KEY).try_into().unwrap(),
    };
    let sam = member(SAM);
    assert_eq!((older.sealed[0], lock_bytes[0]), (1, 1));

    let (second, older_again) = next(&numbered(1), &mut NotRandom::default());
    let both = [notice(&numbered(1)), notice(&second)];
    let older_ones = std::slice::from_ref(&older);
    let opened = KeyRing::open(id(HOUSEHOLD), vec![second], older_ones, &both).unwrap();
    let first = opened.get(1).unwrap();
    assert_eq!(first.fingerprint(), numbered(1).fingerprint());
    assert!(unlock_as(SAM, &sam, lock_bytes, &announced).is_ok());

    // What is made again from the same secrets must be what was stored.
    assert_eq!(older_again.sealed, older.sealed);
    assert_eq!((older_again.number, older_again.sealed_with), (1, 2));
    let locked_again = lock(&numbered(2), SAM, &sam.public(), &mut NotRandom::default());
    assert_eq!(locked_again, lock_bytes);
    assert_eq!(hex(&numbered(2).fingerprint()), STORED_KEY);
    // The public keys are in the signed list of members for good.
    let named = |public: Public| {
        [public.sign.as_bytes(), public.receive.as_bytes()]
            .map(|bytes| hex(&fingerprint(PURPOSE, bytes)))
    };
    assert_eq!(named(sam.public()), STORED_MEMBER);
    assert_eq!(named(link(SAM).public()), STORED_LINK);
}

const STORED_OLDER: &str = "017c9fa136d4413fa6173637e883b6998d32e1d675f88cddffda5a093bc06a3a799e95cfdf39218c9bb6023645b06df1a2749d2326952ed01bd645988ba15ac8301f3655245dcbf81d";
const STORED_KEY: &str = "cdc33b627600c2d552e93e0cddcb5957ac40e67747f59691de1504684c02e6f2";
/// Signing, then receiving.
const STORED_MEMBER: [&str; 2] = [
    "0e154982a03c1eec313211ba0c8b873581e170c88fe36509852e6dbf32256307",
    "a6530ec4e0edebcd551230acad003411c23cad4e5bd23cd8b2eaeb27c1d4168d",
];
const STORED_LINK: [&str; 2] = [
    "bcadc004eaddedfdf0ef591b444b0302287bac4ba7fa167333a03e4d011f8a29",
    "1ee8ab006fbf3607d61a8e5602689794c82bc5cf3c8a91200f2703a2117bcdee",
];
