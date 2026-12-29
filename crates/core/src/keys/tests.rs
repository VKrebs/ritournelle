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

/// The keys from the first to number `last`, and each older one sealed.
fn keys(last: u32, rng: &mut NotRandom) -> (Vec<HouseholdKey>, Vec<Older>) {
    let mut keys = vec![HouseholdKey::first(rng)];
    let mut older = Vec::new();
    for _ in 1..last {
        let (next, old) = keys.last().unwrap().next(id(HOUSEHOLD), rng).unwrap();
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

/// The ring of the newest of these keys, with the older ones as given.
fn ring(mut keys: Vec<HouseholdKey>, older: &[Older]) -> Result<KeyRing, Unreadable> {
    let announced = notices(&keys);
    KeyRing::open(id(HOUSEHOLD), keys.pop().unwrap(), older, &announced)
}

fn copy(key: &HouseholdKey) -> HouseholdKey {
    HouseholdKey {
        number: key.number,
        secret: Secret::from_bytes(*key.secret.expose()),
    }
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
    let ring = KeyRing::open(id(HOUSEHOLD), newest, &older, &notices(&keys)).unwrap();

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
    let (third, second_sealed) = old_keys[1].next(id(HOUSEHOLD), &mut rng).unwrap();
    older.push(second_sealed);
    let locked = lock(&third, SAM, &sam.public(), &mut rng);
    let new_content = content(&third, &mut rng);

    let mut announced = notices(&old_keys);
    announced.push(notice(&third));
    let ring = ring(old_keys, &older[..1]).unwrap();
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
    let second = copy(ring.newest());
    assert!(KeyRing::open(id(HOUSEHOLD), second, &older, &announced).is_err());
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

#[test]
fn a_missing_or_swapped_older_key_is_unreadable() {
    let (keys_of_one, older) = keys(4, &mut NotRandom::default());
    let announced = notices(&keys_of_one);
    let refused = |older: &[Older]| {
        let newest = copy(&keys_of_one[3]);
        KeyRing::open(id(HOUSEHOLD), newest, older, &announced).is_err()
    };
    let as_number = |place: usize, number| Older {
        number,
        ..older[place].clone()
    };
    let [one, two, three] = [0, 1, 2].map(|place| older[place].clone());

    assert!(!refused(&older));
    // Gaps, repeats and too many.
    assert!(refused(&[]));
    assert!(refused(&[two.clone(), three.clone()]));
    assert!(refused(&[one.clone(), three.clone()]));
    assert!(refused(&[one.clone(), two.clone()]));
    assert!(refused(&[one.clone(), one.clone(), three.clone()]));
    assert!(refused(&[
        one.clone(),
        two.clone(),
        three.clone(),
        one.clone()
    ]));
    // Numbers that do not fit.
    for number in [0, 4, 5, u32::MAX] {
        assert!(refused(&[as_number(0, number), two.clone(), three.clone()]));
    }
    // Each under the number of the other.
    assert!(refused(&[as_number(0, 2), as_number(1, 1), three.clone()]));
    // Changed or cut bytes.
    for sealed in [vec![], vec![1], older[1].sealed[..72].to_vec()] {
        let cut = Older { number: 2, sealed };
        assert!(refused(&[one.clone(), cut, three.clone()]));
    }
}

/// A removed member who held key 3 seals keys of their own for 1 and 2, and a
/// dishonest server gives them in place of the real ones.
#[test]
fn older_keys_that_the_list_does_not_announce_are_refused() {
    let mut rng = NotRandom::default();
    let (real, older) = keys(4, &mut rng);
    let announced = notices(&real);
    let third = copy(&real[2]);
    let false_two = HouseholdKey {
        number: 2,
        secret: Secret::random(&mut rng),
    };
    let false_one = HouseholdKey {
        number: 1,
        secret: Secret::random(&mut rng),
    };
    let mut seal_with = |with: &HouseholdKey, old: &HouseholdKey| {
        let about = older_about_of(id(HOUSEHOLD), old.number, with.number);
        let sealed = seal(
            &with.secret,
            OLDER_PURPOSE,
            &about,
            old.secret.expose(),
            &mut rng,
        );
        Older {
            number: old.number,
            sealed,
        }
    };
    let two_by_third = seal_with(&third, &false_two);
    let one_by_false_two = seal_with(&false_two, &false_one);
    let one_by_real_two = seal_with(&real[1], &false_one);
    let opened =
        |older: &[Older]| KeyRing::open(id(HOUSEHOLD), copy(&real[3]), older, &announced).is_ok();

    assert!(opened(&older));
    let last = older[2].clone();
    assert!(!opened(&[one_by_false_two, two_by_third, last.clone()]));
    assert!(!opened(&[one_by_real_two, older[1].clone(), last]));
}

#[test]
fn the_list_announces_every_key_once_and_in_order() {
    let (keys, older) = keys(3, &mut NotRandom::default());
    let announced = notices(&keys);
    let [one, two, three] = [0, 1, 2].map(|place| announced[place]);
    let opened = |notices: &[KeyNotice]| {
        KeyRing::open(id(HOUSEHOLD), copy(&keys[2]), &older, notices).is_ok()
    };
    let other = |notice: KeyNotice| KeyNotice {
        fingerprint: [0; 32],
        ..notice
    };

    assert!(opened(&[one, two, three]));
    // Too few, too many, repeats and another order.
    assert!(!opened(&[]));
    assert!(!opened(&[two, three]));
    assert!(!opened(&[one, two]));
    assert!(!opened(&[one, two, three, three]));
    assert!(!opened(&[one, one, three]));
    assert!(!opened(&[two, one, three]));
    assert!(!opened(&[three, two, one]));
    // Another fingerprint, for the newest as for an older one.
    assert!(!opened(&[other(one), two, three]));
    assert!(!opened(&[one, two, other(three)]));
    // The right fingerprint under another number.
    assert!(!opened(&[one, two, KeyNotice { number: 4, ..three }]));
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
            sealed: seal(&keys[1].secret, OLDER_PURPOSE, &about, secret, &mut rng),
        }
    };
    let opened = |household, older: Older| {
        let newest = copy(&keys[1]);
        KeyRing::open(id(household), newest, &[older], &announced).is_ok()
    };

    assert!(opened(HOUSEHOLD, sealed_for(HOUSEHOLD, 1, 2)));
    assert!(!opened(HOUSEHOLD, sealed_for(9, 1, 2)));
    assert!(!opened(HOUSEHOLD, sealed_for(HOUSEHOLD, 2, 2)));
    assert!(!opened(HOUSEHOLD, sealed_for(HOUSEHOLD, 1, 3)));
    // Nor when it is the device that looks at another household.
    let real = HouseholdKey::next(&keys[0], id(HOUSEHOLD), &mut NotRandom::default());
    let (second, older) = real.unwrap();
    let both = [announced[0], notice(&second)];
    let ring = KeyRing::open(id(9), second, &[older], &both);
    assert!(ring.is_err());
}

#[test]
fn a_new_key_does_not_follow_from_the_present_one() {
    let mut rng = NotRandom::default();
    let present = HouseholdKey::first(&mut rng);

    let (one, _) = present.next(id(HOUSEHOLD), &mut rng).unwrap();
    let (other, _) = present.next(id(HOUSEHOLD), &mut rng).unwrap();

    assert_ne!(one.fingerprint(), other.fingerprint());
}

#[test]
fn a_number_with_no_next_stops_without_overflow() {
    let mut rng = NotRandom::default();
    let last = numbered(u32::MAX);

    assert!(last.next(id(HOUSEHOLD), &mut rng).is_none());
    // Nothing is set aside for the four thousand million keys before it.
    assert!(KeyRing::open(id(HOUSEHOLD), last, &[], &[]).is_err());
    assert!(
        numbered(u32::MAX - 1)
            .next(id(HOUSEHOLD), &mut rng)
            .is_some()
    );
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
    assert_eq!(format!("{:#?}", ring(keys, &older).unwrap()), "KeyRing");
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
        sealed: unhex(STORED_OLDER),
    };
    let lock_bytes: &[u8] = include_bytes!("stored/locked.bin");
    let announced = KeyNotice {
        number: 2,
        fingerprint: unhex(STORED_KEY).try_into().unwrap(),
    };
    let sam = member(SAM);
    assert_eq!((older.sealed[0], lock_bytes[0]), (1, 1));

    let (second, older_again) = numbered(1)
        .next(id(HOUSEHOLD), &mut NotRandom::default())
        .unwrap();
    let both = [notice(&numbered(1)), notice(&second)];
    let older_ones = std::slice::from_ref(&older);
    let opened = KeyRing::open(id(HOUSEHOLD), second, older_ones, &both).unwrap();
    let first = opened.get(1).unwrap();
    assert_eq!(first.fingerprint(), numbered(1).fingerprint());
    assert!(unlock_as(SAM, &sam, lock_bytes, &announced).is_ok());

    // What is made again from the same secrets must be what was stored.
    assert_eq!(older_again.sealed, older.sealed);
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
