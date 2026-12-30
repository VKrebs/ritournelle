//! The tests of `crypto`.

use super::test_random::NotRandom;
use sha2::{Digest, Sha256};

use super::*;

const PURPOSE: &str = "ritournelle/v1/test";
const OTHER_PURPOSE: &str = "ritournelle/v1/other";
const ABOUT: &[u8] = b"household 1";
const CONTENT: &[u8] = b"water the plants";

/// The smallest work that Argon2 takes, so that tests are fast.
const SMALL: (u32, u32) = (8, 1);

fn secret(byte: u8) -> Secret {
    Secret::from_bytes([byte; 32])
}

fn receiving(byte: u8) -> Receiving {
    Receiving::new(&secret(byte))
}

fn signing(byte: u8) -> Signing {
    Signing::new(&secret(byte))
}

fn sealed(content: &[u8]) -> Vec<u8> {
    seal(
        &secret(1),
        PURPOSE,
        ABOUT,
        content,
        &mut NotRandom::default(),
    )
}

fn locked_to(to: &ReceivingPublic, content: &[u8]) -> Vec<u8> {
    lock_to(to, PURPOSE, ABOUT, content, &mut NotRandom::default()).unwrap()
}

fn locked(content: &[u8]) -> Vec<u8> {
    locked_to(&receiving(2).public(), content)
}

/// The first `split` bytes of one, then the rest of the other.
fn mixed(first: &[u8], rest: &[u8], split: usize) -> Vec<u8> {
    [&first[..split], &rest[split..]].concat()
}

/// A copy with one bit of one byte changed: the lowest at an even place, the
/// highest at an odd one.
fn with_one_bit_changed(bytes: &[u8], place: usize) -> Vec<u8> {
    let mut other = bytes.to_vec();
    other[place] ^= if place.is_multiple_of(2) { 0x01 } else { 0x80 };
    other
}

/// Each byte in turn, changed.
fn changed(bytes: &[u8]) -> impl Iterator<Item = Vec<u8>> {
    (0..bytes.len()).map(|place| with_one_bit_changed(bytes, place))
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
fn what_is_sealed_opens_only_with_the_same_key_purpose_and_about() {
    let sealed = sealed(CONTENT);
    let open_with = |key, purpose, about| open(&secret(key), purpose, about, &sealed);

    assert_eq!(open_with(1, PURPOSE, ABOUT).unwrap().as_slice(), CONTENT);
    assert_eq!(open_with(2, PURPOSE, ABOUT), Err(Unreadable));
    assert_eq!(open_with(1, OTHER_PURPOSE, ABOUT), Err(Unreadable));
    assert_eq!(open_with(1, PURPOSE, b"household 2"), Err(Unreadable));
}

#[test]
fn what_is_locked_opens_only_for_its_receiver_purpose_and_about() {
    let locked = locked(CONTENT);
    let unlock_with = |with, purpose, about| unlock(&receiving(with), purpose, about, &locked);

    assert_eq!(unlock_with(2, PURPOSE, ABOUT).unwrap().as_slice(), CONTENT);
    assert_eq!(unlock_with(4, PURPOSE, ABOUT), Err(Unreadable));
    assert_eq!(unlock_with(2, OTHER_PURPOSE, ABOUT), Err(Unreadable));
    assert_eq!(unlock_with(2, PURPOSE, b"household 2"), Err(Unreadable));
}

#[test]
fn a_change_of_any_sealed_byte_is_noticed() {
    let key = secret(1);
    for other in changed(&sealed(CONTENT)) {
        assert_eq!(open(&key, PURPOSE, ABOUT, &other), Err(Unreadable));
    }
}

#[test]
fn a_change_of_any_locked_byte_is_noticed() {
    let with = receiving(2);
    for other in changed(&locked(CONTENT)) {
        assert_eq!(unlock(&with, PURPOSE, ABOUT, &other), Err(Unreadable));
    }
}

/// Changes these bytes of a signature, one at a time, and expects each refused.
fn refuses_a_change_of_each_byte_of_a_signature(places: std::ops::Range<usize>) {
    let public = signing(1).public();
    let signature = signing(1).sign(PURPOSE, CONTENT);
    assert_eq!(verify(&public, PURPOSE, CONTENT, &signature), Ok(()));
    for place in places {
        let other = with_one_bit_changed(signature.as_bytes(), place);
        let other = Signature::from_slice(&other).unwrap();
        assert_eq!(
            verify(&public, PURPOSE, CONTENT, &other),
            Err(Unreadable),
            "byte {place}"
        );
    }
}

// In two halves, which run side by side: each try is a whole verification.
#[test]
fn a_change_of_any_byte_in_the_first_half_of_a_signature_is_noticed() {
    refuses_a_change_of_each_byte_of_a_signature(0..(64 + 3309) / 2);
}

#[test]
fn a_change_of_any_byte_in_the_second_half_of_a_signature_is_noticed() {
    refuses_a_change_of_each_byte_of_a_signature((64 + 3309) / 2..64 + 3309);
}

#[test]
fn a_change_of_the_content_or_the_public_key_is_noticed() {
    let public = signing(1).public();
    let signature = signing(1).sign(PURPOSE, CONTENT);
    for other in changed(CONTENT) {
        assert_eq!(
            verify(&public, PURPOSE, &other, &signature),
            Err(Unreadable)
        );
    }
    // The Ed25519 key and the start of the ML-DSA one, then every 61st byte of
    // the rest: each try reads the whole key anew.
    for place in (0..64).chain((64..32 + 1952).step_by(61)) {
        let other = with_one_bit_changed(public.as_bytes(), place);
        let other = SigningPublic::from_slice(&other).unwrap();
        assert_eq!(
            verify(&other, PURPOSE, CONTENT, &signature),
            Err(Unreadable),
            "byte {place}"
        );
    }
}

#[test]
fn both_signatures_must_fit() {
    let (public, other) = (signing(1).public(), signing(2).public());
    let signature = signing(1).sign(PURPOSE, CONTENT);
    let strange = signing(2).sign(PURPOSE, CONTENT);
    assert_eq!(verify(&public, PURPOSE, CONTENT, &signature), Ok(()));

    // Each half in turn is that of another key.
    for (first, rest) in [(&strange, &signature), (&signature, &strange)] {
        let mixed = mixed(first.as_bytes(), rest.as_bytes(), ED25519_SIGNATURE);
        let mixed = Signature::from_slice(&mixed).unwrap();
        assert_eq!(verify(&public, PURPOSE, CONTENT, &mixed), Err(Unreadable));
    }
    for (first, rest) in [(&other, &public), (&public, &other)] {
        let mixed = mixed(first.as_bytes(), rest.as_bytes(), ED25519_PUBLIC);
        let mixed = SigningPublic::from_slice(&mixed).unwrap();
        assert_eq!(
            verify(&mixed, PURPOSE, CONTENT, &signature),
            Err(Unreadable)
        );
    }
}

/// A signature binds the whole public key: nobody can put a half of their own
/// beside a half of Sam's, and pass off what Sam signed as signed by that key.
#[test]
fn a_signature_does_not_serve_a_key_that_shares_one_half() {
    let (sam, own) = (signing(1), signing(2));
    let (sam_public, own_public) = (sam.public(), own.public());
    let by_sam = sam.sign(PURPOSE, CONTENT);

    for own_first in [true, false] {
        let (first, rest) = match own_first {
            true => (&own_public, &sam_public),
            false => (&sam_public, &own_public),
        };
        let public = mixed(first.as_bytes(), rest.as_bytes(), ED25519_PUBLIC);
        let public = SigningPublic::from_slice(&public).unwrap();
        // Their own half is made for the mixed key; the other is Sam's.
        let message = signed(&public, PURPOSE, CONTENT);
        let signature = if own_first {
            let half = own.sign_classic(&message);
            mixed(&half, by_sam.as_bytes(), ED25519_SIGNATURE)
        } else {
            let half = own.sign_quantum(&message);
            [&by_sam.as_bytes()[..ED25519_SIGNATURE], &half].concat()
        };
        let signature = Signature::from_slice(&signature).unwrap();

        let verified = verify(&public, PURPOSE, CONTENT, &signature);
        assert_eq!(verified, Err(Unreadable), "own first: {own_first}");
    }
}

#[test]
fn both_halves_of_a_lock_count() {
    let (own, other) = (receiving(2).public(), receiving(4).public());
    // ML-KEM in the first 1184 bytes, X25519 in the last 32.
    for (first, rest) in [(&other, &own), (&own, &other)] {
        let mixed = mixed(first.as_bytes(), rest.as_bytes(), 1184);
        let locked = locked_to(&ReceivingPublic::from_slice(&mixed).unwrap(), CONTENT);
        for with in [2, 4] {
            let opened = unlock(&receiving(with), PURPOSE, ABOUT, &locked);
            assert_eq!(opened, Err(Unreadable));
        }
    }
}

#[test]
fn nothing_is_locked_to_what_is_not_a_public_key() {
    // Numbers that ML-KEM does not allow.
    let to = ReceivingPublic::from_slice(&[0xff; 1216]).unwrap();
    let locked = lock_to(&to, PURPOSE, ABOUT, CONTENT, &mut NotRandom::default());
    assert_eq!(locked, Err(UnusableKey));
}

#[test]
fn a_public_key_or_signature_has_exactly_one_size() {
    let receiving = receiving(1).public();
    let public = signing(1).public();
    let signature = signing(1).sign(PURPOSE, CONTENT);
    assert_eq!(
        (receiving.as_bytes().len(), public.as_bytes().len()),
        (1216, 32 + 1952)
    );
    assert_eq!(signature.as_bytes().len(), 64 + 3309);
    assert!(ReceivingPublic::from_slice(receiving.as_bytes()) == Ok(receiving.clone()));
    assert!(SigningPublic::from_slice(public.as_bytes()) == Ok(public.clone()));
    assert!(Signature::from_slice(signature.as_bytes()) == Ok(signature.clone()));

    let longer = |bytes: &[u8]| [bytes, &[0]].concat();
    for wrong in [
        vec![],
        receiving.as_bytes()[1..].to_vec(),
        longer(receiving.as_bytes()),
    ] {
        assert_eq!(ReceivingPublic::from_slice(&wrong), Err(Unreadable));
    }
    for wrong in [
        vec![],
        public.as_bytes()[1..].to_vec(),
        longer(public.as_bytes()),
    ] {
        assert_eq!(SigningPublic::from_slice(&wrong), Err(Unreadable));
    }
    for wrong in [
        vec![],
        signature.as_bytes()[1..].to_vec(),
        longer(signature.as_bytes()),
    ] {
        assert_eq!(Signature::from_slice(&wrong), Err(Unreadable));
    }
}

#[test]
fn keys_and_signatures_of_any_content_are_refused_without_panic() {
    let signature = signing(1).sign(PURPOSE, CONTENT);
    let public = signing(1).public();
    for byte in [0x00, 0x7f, 0xff] {
        let bad_public = SigningPublic::from_slice(&[byte; 1984]).unwrap();
        let bad_signature = Signature::from_slice(&[byte; 3373]).unwrap();
        for (public, signature) in [(&bad_public, &signature), (&public, &bad_signature)] {
            let verified = verify(public, PURPOSE, CONTENT, signature);
            assert_eq!(verified, Err(Unreadable));
        }
        // And the second half alone, behind a first one that fits.
        let half = mixed(signature.as_bytes(), bad_signature.as_bytes(), 64);
        let half = Signature::from_slice(&half).unwrap();
        assert_eq!(verify(&public, PURPOSE, CONTENT, &half), Err(Unreadable));
    }
}

#[test]
fn sealing_twice_gives_different_bytes() {
    let mut rng = NotRandom::default();
    let key = secret(1);
    let first = seal(&key, PURPOSE, ABOUT, CONTENT, &mut rng);
    let second = seal(&key, PURPOSE, ABOUT, CONTENT, &mut rng);
    assert_ne!(first, second);

    let to = receiving(2).public();
    let first = lock_to(&to, PURPOSE, ABOUT, CONTENT, &mut rng).unwrap();
    let second = lock_to(&to, PURPOSE, ABOUT, CONTENT, &mut rng).unwrap();
    assert_ne!(first, second);

    assert_ne!(
        *Secret::random(&mut rng).expose(),
        *Secret::random(&mut rng).expose()
    );
}

#[test]
fn anything_too_short_is_unreadable() {
    let key = secret(1);
    let with = receiving(2);
    // Format, random number and tag; format, what X-Wing sends along and tag.
    let sealed = sealed(b"");
    let locked = locked(b"");
    assert_eq!((sealed.len(), locked.len()), (1 + 24 + 16, 1 + 1120 + 16));
    assert!(open(&key, PURPOSE, ABOUT, &sealed).unwrap().is_empty());
    assert!(unlock(&with, PURPOSE, ABOUT, &locked).unwrap().is_empty());

    for length in 0..sealed.len() {
        for short in [&sealed[..length], &vec![FORMAT; length]] {
            assert_eq!(open(&key, PURPOSE, ABOUT, short), Err(Unreadable));
        }
    }
    for length in 0..locked.len() {
        for short in [&locked[..length], &vec![FORMAT; length]] {
            assert_eq!(unlock(&with, PURPOSE, ABOUT, short), Err(Unreadable));
        }
    }
}

#[test]
fn a_signature_for_one_purpose_does_not_serve_another() {
    let public = signing(1).public();
    let signature = signing(1).sign(PURPOSE, CONTENT);

    let other = verify(&public, OTHER_PURPOSE, CONTENT, &signature);
    assert_eq!(other, Err(Unreadable));
    let other = verify(&signing(2).public(), PURPOSE, CONTENT, &signature);
    assert_eq!(other, Err(Unreadable));
}

#[test]
fn a_signature_that_fits_every_content_is_refused() {
    // An Ed25519 public key of small order, with a signature that the lenient
    // rule accepts whatever was signed. The other half is in order.
    let mut weak = [0; 64];
    weak[0] = 1;
    let public = mixed(&weak, signing(1).public().as_bytes(), ED25519_PUBLIC);
    let public = SigningPublic::from_slice(&public).unwrap();
    // Made for this mixed key, so that only the weak half can be at fault.
    let quantum = signing(1).sign_quantum(&signed(&public, PURPOSE, CONTENT));
    let signature = [&weak[..], &quantum].concat();
    let signature = Signature::from_slice(&signature).unwrap();

    let verified = verify(&public, PURPOSE, CONTENT, &signature);
    assert_eq!(verified, Err(Unreadable));
}

#[test]
fn purpose_and_content_cannot_be_shifted_into_each_other() {
    let public = signing(1).public();
    let signature = signing(1).sign("ab", b"c");
    assert_eq!(verify(&public, "a", b"bc", &signature), Err(Unreadable));
    assert_ne!(fingerprint("ab", b"c"), fingerprint("a", b"bc"));
    assert_ne!(*bound("ab", b"c"), *bound("a", b"bc"));
}

#[test]
fn two_fingerprints_are_the_same_only_with_every_bit() {
    let one = fingerprint(PURPOSE, CONTENT);

    assert!(is_same(&one, &one.clone()));
    assert!(!is_same(&one, &fingerprint(OTHER_PURPOSE, CONTENT)));
    for bit in 0..256 {
        let mut other = one;
        other[bit / 8] ^= 1 << (bit % 8);
        assert!(!is_same(&one, &other), "{bit}");
        assert!(!is_same(&other, &one), "{bit}");
    }
}

#[test]
fn each_purpose_gets_its_own_key() {
    let secret = secret(1);
    let derived = secret.derive(PURPOSE);
    assert_eq!(derived.expose(), secret.derive(PURPOSE).expose());
    assert_ne!(*derived.0, *secret.0);
    assert_ne!(*derived.0, *secret.derive(OTHER_PURPOSE).0);
}

/// The texts that could be mistaken for one another if a use had no label.
const SAME_TEXTS: [&str; 4] = [
    PURPOSE,
    "",
    "ritournelle/v1/signing-key",
    "ritournelle/v1/receiving-key",
];

#[test]
fn what_is_derived_is_never_the_key_that_seals_or_a_key_pair() {
    let secret = secret(1);
    for text in SAME_TEXTS {
        // A derived secret may be handed out: it must open and sign nothing.
        let derived = secret.derive(text);
        let sealed = seal(&secret, text, ABOUT, CONTENT, &mut NotRandom::default());
        let nonce = sealed[1..25].try_into().unwrap();
        let with_derived = xchacha_seal(&derived.0, nonce, &bound(text, ABOUT), CONTENT);
        assert_ne!(sealed[25..], with_derived, "sealing, {text:?}");

        let signing = Signing::from_seeds(&derived.0, &derived.0).public();
        let own = Signing::new(&secret).public();
        assert_ne!(own.as_bytes()[..32], signing.as_bytes()[..32], "{text:?}");
        assert_ne!(own.as_bytes()[32..], signing.as_bytes()[32..], "{text:?}");
        let receiving = Receiving::from_private(&derived.0).public();
        assert_ne!(Receiving::new(&secret).public(), receiving, "{text:?}");
    }
}

#[test]
fn labels_and_purposes_cannot_run_into_each_other() {
    let secret = secret(1);
    assert_ne!(*secret.expand("ab", "c").0, *secret.expand("a", "bc").0);
    let uses = [
        DERIVE,
        SEAL,
        ED25519_KEY,
        MLDSA_KEY,
        RECEIVING_KEY,
        FROM_SHORT,
    ];
    for (place, label) in uses.iter().enumerate() {
        for other in &uses[place + 1..] {
            let (one, two) = (secret.expand(label, PURPOSE), secret.expand(other, PURPOSE));
            assert_ne!(*one.0, *two.0, "{label} and {other}");
        }
    }
}

#[test]
fn moving_a_secret_does_not_copy_its_bytes() {
    let mut rng = NotRandom::default();
    let secrets = [
        Secret::random(&mut rng),
        Secret::from_slice(&[1; 32]).unwrap(),
        Secret::from_bytes([1; 32]),
        secret(1).derive(PURPOSE),
    ];
    for secret in secrets {
        let before = secret.expose().as_ptr();
        let moved = Box::new(secret);
        assert_eq!(moved.expose().as_ptr(), before);
    }
}

#[test]
fn each_signing_key_has_a_seed_of_its_own() {
    let secret = secret(1);
    assert_ne!(ED25519_KEY, MLDSA_KEY);
    let ed25519 = secret.expand(ED25519_KEY, "");
    let mldsa = secret.expand(MLDSA_KEY, "");
    let expected = Signing::from_seeds(&ed25519.0, &mldsa.0).public();
    assert!(Signing::new(&secret).public() == expected);
}

#[test]
fn a_secret_is_read_from_exactly_32_bytes() {
    let bytes: Vec<u8> = (0..33).collect();
    let read = Secret::from_slice(&bytes[..32]).unwrap();
    assert_eq!(read.expose().as_slice(), &bytes[..32]);
    for wrong in [&bytes[..0], &bytes[..16], &bytes[..31], &bytes[..33]] {
        assert!(matches!(Secret::from_slice(wrong), Err(Unreadable)));
    }
}

#[test]
fn sixteen_secret_bytes_make_a_secret_for_one_purpose() {
    let made = |byte, purpose| *Secret::from_short(&[byte; 16], purpose).0;
    let first = made(1, PURPOSE);

    assert_eq!(first, made(1, PURPOSE));
    assert_ne!(first, made(2, PURPOSE));
    assert_ne!(first, made(1, OTHER_PURPOSE));
    // Nor is it what 32 bytes that begin the same way would derive.
    let mut long = [0; 32];
    long[..16].fill(1);
    assert_ne!(first, *Secret::from_bytes(long).derive(PURPOSE).0);
}

#[test]
fn a_password_is_stretched_the_same_way_only_for_the_same_salt_and_work() {
    let stretched = |password: &[u8], salt: u8, memory, passes| {
        *stretch(password, &[salt; 16], memory, passes).unwrap().0
    };
    let (memory, passes) = SMALL;
    let first = stretched(b"password", 1, memory, passes);

    assert_eq!(first, stretched(b"password", 1, memory, passes));
    assert_ne!(first, stretched(b"passwore", 1, memory, passes));
    assert_ne!(first, stretched(b"password", 2, memory, passes));
    assert_ne!(first, stretched(b"password", 1, memory + 8, passes));
    assert_ne!(first, stretched(b"password", 1, memory, passes + 1));
}

#[test]
fn work_that_cannot_be_done_is_refused() {
    // No memory and no pass, too little memory, no pass, one KiB over the most
    // that is allowed, and four terabytes.
    for (memory, passes) in [(0, 0), (7, 1), (8, 0), ((1 << 20) + 1, 1), (u32::MAX, 1)] {
        let stretched = stretch(b"password", &[1; 16], memory, passes);
        assert!(
            matches!(stretched, Err(UnusableWork)),
            "{memory} and {passes}"
        );
    }
}

#[test]
fn secrets_cannot_be_printed() {
    assert_eq!(format!("{:?}", secret(7)), "Secret");
    assert_eq!(format!("{:#?}", receiving(7)), "Receiving");
    assert_eq!(format!("{:#?}", signing(7)), "Signing");
    // Nor do the long public values fill a screen.
    let shown = format!("{:?}", receiving(7).public());
    assert_eq!(shown, "ReceivingPublic");
    let shown = format!("{:?}", signing(7).public());
    assert_eq!(shown, "SigningPublic");
    let shown = format!("{:?}", signing(7).sign(PURPOSE, CONTENT));
    assert_eq!(shown, "Signature");
}

/// The SHA-256 of what is too long to write out here.
fn digest(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

#[test]
fn a_public_key_that_cannot_be_used_is_told() {
    assert_eq!(receiving(2).public().check_usable(), Ok(()));
    assert_eq!(signing(1).public().check_usable(), Ok(()));

    let receiving_public = ReceivingPublic::from_slice(&[0xff; RECEIVING_PUBLIC]).unwrap();
    assert_eq!(receiving_public.check_usable(), Err(UnusableKey));
    // As `lock_to` finds.
    let mut rng = NotRandom::default();
    let locked = lock_to(&receiving_public, PURPOSE, ABOUT, CONTENT, &mut rng);
    assert_eq!(locked, Err(UnusableKey));

    // Not a point of the curve, and points with which a signature proves nothing.
    let points = [(2, 0), (1, 0), (0, 0), (0, 0x80)];
    for (first, last) in points {
        let mut bytes = signing(1).public().as_bytes().to_vec();
        bytes[..32].fill(0);
        (bytes[0], bytes[31]) = (first, last);
        let public = SigningPublic::from_slice(&bytes).unwrap();
        assert_eq!(public.check_usable(), Err(UnusableKey), "{first} {last}");
    }
}

#[test]
fn stored_forms_still_open() {
    // Bytes of format 1, made with fixed randomness. A change that no longer
    // reads them would lose what households stored.
    let sealed = unhex(STORED_SEALED);
    let lock: &[u8] = include_bytes!("stored/locked.bin");
    let signature: &[u8] = include_bytes!("stored/signature.bin");
    let (with, signer) = (receiving(2), signing(1));
    assert_eq!((sealed[0], lock[0]), (1, 1));

    let opened = open(&secret(1), PURPOSE, ABOUT, &sealed).unwrap();
    assert_eq!(opened.as_slice(), CONTENT);
    let opened = unlock(&with, PURPOSE, ABOUT, lock).unwrap();
    assert_eq!(opened.as_slice(), CONTENT);
    let stored = Signature::from_slice(signature).unwrap();
    let verified = verify(&signer.public(), PURPOSE, CONTENT, &stored);
    assert_eq!(verified, Ok(()));

    // What is made again from the same secrets must be what was stored.
    assert_eq!(digest(&locked(CONTENT)), STORED_LOCKED);
    assert_eq!(
        digest(signer.sign(PURPOSE, CONTENT).as_bytes()),
        STORED_SIGNATURE
    );
    assert_eq!(digest(signer.public().as_bytes()), STORED_SIGNING_PUBLIC);
    assert_eq!(digest(with.public().as_bytes()), STORED_RECEIVING_PUBLIC);
    assert_eq!(hex(secret(1).derive(PURPOSE).expose()), STORED_DERIVED);
    assert_eq!(hex(&fingerprint(PURPOSE, CONTENT)), STORED_FINGERPRINT);
    let stretched = stretch(b"password", &[1; 16], SMALL.0, SMALL.1).unwrap();
    assert_eq!(hex(stretched.expose()), STORED_STRETCHED);
    let short = Secret::from_short(&[1; 16], PURPOSE);
    assert_eq!(hex(short.expose()), STORED_FROM_SHORT);
}

const STORED_SEALED: &str = "01af5570f5a1810b7af78caf4bc70a660f0df51e42baf91d4d29c65cebaa6fe5f0bbad41836e56cbeea60084caf7da802527db68caa8512b5d";
const STORED_LOCKED: &str = "f116b2fab5d4c11f570ba6703058329117f825f1d4de92eaee44772656c7e436";
const STORED_SIGNATURE: &str = "1a99e34d4e05a70aa2434b7c91f7fa253b580d96f864225a390c3ba9cbf9cee8";
const STORED_SIGNING_PUBLIC: &str =
    "85156bee8660b273d70a2be1dbf8edaa44777d2bdb027915ffdd7b90e2ecff40";
const STORED_RECEIVING_PUBLIC: &str =
    "d0a907b45412fb8a413aaf8c18ce0026b09fb3d4cfbd7f5a147ce475420592ed";
const STORED_DERIVED: &str = "20f00c4913606d4b565dd494876dd282ee0c43939d061ca05d078d13ea9cd679";
const STORED_FINGERPRINT: &str = "68c254d3025099bce4d6a7af48012d1d0c37e2b5483be5e6ab063b44f03c564b";
const STORED_STRETCHED: &str = "55dbcec536a7ea872cbe528dfbbdb777efd2d13a7c8ea45133d0f58684ca1fe7";
const STORED_FROM_SHORT: &str = "17ae8898aebc4d08092849dbcafb536a9bd1b30d64f50009e5cc599139d5db5d";
