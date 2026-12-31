//! The tests of `unlock`.

use super::*;
use crate::crypto::seal;
use crate::crypto::test_random::NotRandom;

/// The smallest work that Argon2 takes, so that tests are fast.
const SMALL: Work = Work {
    memory_kib: 8,
    passes: 1,
    salt: [7; 16],
};

const PASSWORD: &str = "correct horse battery staple";
const MEANS: [Means; 3] = [Means::Password, Means::Passkey, Means::Recovery];
const HOUSEHOLD: u8 = 1;
const SAM: u8 = 2;

fn id(byte: u8) -> Id {
    Id::from_bytes([byte; 16])
}

const SINCE: Place = Place {
    number: 7,
    fingerprint: [8; 32],
};

fn bundle() -> Bundle {
    Bundle {
        household: id(HOUSEHOLD),
        member: id(SAM),
        secret: MemberSecret::from_slice(&[5; 32]).unwrap(),
        anchor: Anchor([6; 32]),
        since: SINCE,
    }
}

fn user(name: &str) -> UserName {
    UserName::parse(name).unwrap()
}

fn sam() -> UserName {
    user("sam")
}

fn password(text: &str) -> (Proof, UnlockKey) {
    from_password_for_tests(&sam(), text, &SMALL).unwrap()
}

fn code() -> RecoveryCode {
    RecoveryCode::random(&mut NotRandom::default())
}

/// The key that each means gives.
fn key(means: Means) -> UnlockKey {
    match means {
        Means::Password => password(PASSWORD).1,
        Means::Passkey => from_passkey(&[3; 32]),
        Means::Recovery => code().unlock_key(),
    }
}

fn locked(means: Means) -> Vec<u8> {
    lock(&bundle(), means, &key(means), &mut NotRandom::default())
}

fn open_as_sam(means: Means, key: &UnlockKey, locked: &[u8]) -> Result<Bundle, Unreadable> {
    unlock(id(HOUSEHOLD), id(SAM), means, key, locked)
}

fn refused(result: Result<Bundle, Unreadable>) -> bool {
    matches!(result, Err(Unreadable))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn each_means_opens_the_same_bundle() {
    for means in MEANS {
        let opened = open_as_sam(means, &key(means), &locked(means)).unwrap();

        assert_eq!(opened.household, id(HOUSEHOLD));
        assert_eq!(opened.member, id(SAM));
        assert_eq!(opened.secret.to_bytes(), &[5; 32]);
        assert_eq!(opened.anchor, Anchor([6; 32]));
        assert_eq!(opened.since, SINCE);
    }
}

#[test]
fn one_means_does_not_open_the_lock_of_another() {
    for means in MEANS {
        for other in MEANS.into_iter().filter(|other| *other != means) {
            assert!(refused(open_as_sam(means, &key(other), &locked(means))));
            assert!(refused(open_as_sam(other, &key(means), &locked(means))));
        }
    }
}

#[test]
fn a_bundle_reads_back_from_exactly_its_bytes() {
    let bytes = bundle().to_bytes();
    let parts = [
        &[HOUSEHOLD; 16][..],
        &[SAM; 16],
        &[5; 32],
        &[6; 32],
        &[0, 0, 0, 7],
        &[8; 32],
    ]
    .concat();
    let read = Bundle::from_slice(&bytes).unwrap();

    assert_eq!(*bytes, parts);
    assert_eq!(read.household, id(HOUSEHOLD));
    assert_eq!(read.member, id(SAM));
    assert_eq!(read.secret.to_bytes(), &[5; 32]);
    assert_eq!(read.anchor, Anchor([6; 32]));
    assert_eq!(read.since, SINCE);
    // Neither bytes left over nor bytes missing.
    assert!(refused(Bundle::from_slice(&[&parts[..], &[0]].concat())));
    for length in 0..parts.len() {
        assert!(refused(Bundle::from_slice(&parts[..length])), "{length}");
    }
}

#[test]
fn a_lock_opens_only_for_its_household_and_member() {
    let (key, locked) = (key(Means::Password), locked(Means::Password));
    let open_for =
        |household, member| unlock(id(household), id(member), Means::Password, &key, &locked);

    assert!(refused(open_for(9, SAM)));
    assert!(refused(open_for(HOUSEHOLD, 9)));
}

#[test]
fn a_bundle_that_names_another_household_or_member_is_refused() {
    let key = key(Means::Passkey);
    let about = about(id(HOUSEHOLD), id(SAM), Means::Passkey);
    let sealed = |household, member, length: usize| {
        let mut content = [&[household; 16][..], &[member; 16], &[5; 32], &[6; 32]].concat();
        content.resize(length, 0);
        seal(
            &key.0,
            LOCK_PURPOSE,
            &about,
            &content,
            &mut NotRandom::default(),
        )
    };
    let opens = |locked: &[u8]| !refused(open_as_sam(Means::Passkey, &key, locked));

    assert!(opens(&sealed(HOUSEHOLD, SAM, 132)));
    assert!(!opens(&sealed(9, SAM, 132)));
    assert!(!opens(&sealed(HOUSEHOLD, 9, 132)));
    // Neither bytes left over nor bytes missing.
    assert!(!opens(&sealed(HOUSEHOLD, SAM, 133)));
    assert!(!opens(&sealed(HOUSEHOLD, SAM, 131)));
}

#[test]
fn a_changed_or_cut_lock_does_not_open() {
    let (key, locked) = (key(Means::Passkey), locked(Means::Passkey));
    let opens = |other: &[u8]| !refused(open_as_sam(Means::Passkey, &key, other));

    for place in 0..locked.len() {
        let mut other = locked.clone();
        other[place] ^= 1;
        assert!(!opens(&other), "byte {place}");
        assert!(!opens(&locked[..place]), "cut to {place}");
    }
}

/// Bits that a code was written from, and the code. Members keep it on paper,
/// so it must read the same for good.
const KNOWN_BITS: [u8; 16] = [
    0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff,
];
const WRITTEN: &str = "008J-4CT4-ANK7-F24S-NAXW-SQFE-ZWXR";

#[test]
fn a_recovery_code_keeps_its_written_form() {
    let code = RecoveryCode(Zeroizing::new(KNOWN_BITS));

    assert_eq!(code.to_string(), WRITTEN);
    assert_eq!(WRITTEN.parse::<RecoveryCode>().unwrap().0, code.0);
}

/// The lock of each means, as the server keeps it. They must open for good, so
/// neither a key nor what a lock belongs to may change unnoticed.
#[test]
fn a_lock_keeps_its_stored_form_for_each_means() {
    let recovery = WRITTEN.parse::<RecoveryCode>().unwrap().unlock_key();
    let kept = [
        (Means::Password, password(PASSWORD).1, STORED_BY_PASSWORD),
        (Means::Passkey, from_passkey(&[3; 32]), STORED_BY_PASSKEY),
        (Means::Recovery, recovery, STORED_BY_RECOVERY),
    ];

    for (means, key, stored) in kept {
        let made = lock(&bundle(), means, &key, &mut NotRandom::default());

        assert_eq!(hex(&made), stored, "{means:?}");
        assert!(open_as_sam(means, &key, &made).is_ok(), "{means:?}");
    }
}

const STORED_BY_PASSWORD: &str = "\
    01af5570f5a1810b7af78caf4bc70a660f0df51e42baf91d4dc156e5e7735f15\
     6e6d5686465eaad1084df9c7e9c7bac9df28a137f119bd4e15a4b29be7160bad\
     587e7cf52e78e4f011a25d9c47d6021d40e4e4e4715a9721cc400e88a3a57ba1\
     b81f80419509fb53a9a1f373b235f82bc6e895d9ecbf7e5c0d57efd59a4866ce\
     5dc00ed76d42dc0adb6b5c0e85b7075b7cf956c1072b0f8502c8e78c82588f98\
     b06545cc659db379ce733cdb8a";
const STORED_BY_PASSKEY: &str = "\
    01af5570f5a1810b7af78caf4bc70a660f0df51e42baf91d4d4778f8e54d5879\
     fb7ac7e3e6c3bf6dfae227b7e1649d49230be08ff5d6bdafbfc95affc5b0308f\
     d54b4f1211155d07f4c8553e986c2a7e686bdc448159dd53422ec7fdba699e5a\
     ee1c09225303877734251587000c3efcdeb1623ac262c0b2e2685e105c346079\
     effd96f849b1954be9be11eff85d2285f1b031d1b32dc5ee7adcd5f41c5422ff\
     148725a2689b8f32700c3ed977";
const STORED_BY_RECOVERY: &str = "\
    01af5570f5a1810b7af78caf4bc70a660f0df51e42baf91d4d48d4b417c74635\
     71f97ee9245fc57221ea62b88d13945d92e28d39d2efef8f9dd7e5ed2f063e25\
     2d13656d076c70abdcc67f3d42b4be492158b227f742195ffe09aaa562146395\
     31dec56275a061feece620725655d2a582cc4429c0547844a7241d02f3df2b95\
     c113ea08ee7a94d6bfc4a775aaa7610efc99d95fb56e1058158301b54a686a48\
     54137cb8cdf69350d93e4e89ec";

#[test]
fn the_proof_does_not_unlock() {
    let (proof, key) = password(PASSWORD);
    let locked = lock(&bundle(), Means::Password, &key, &mut NotRandom::default());
    let from_proof = UnlockKey(Secret::from_bytes(*proof.as_bytes()));

    // Nor the key made from it as the key is made from the stretched password,
    // which a proof that is the stretched password would give.
    let derived = UnlockKey(from_proof.0.derive(PASSWORD_PURPOSE));

    assert_ne!(proof.as_bytes(), key.0.expose());
    assert!(refused(open_as_sam(Means::Password, &from_proof, &locked)));
    assert!(refused(open_as_sam(Means::Password, &derived, &locked)));
}

#[test]
fn a_wrong_password_does_not_unlock() {
    for wrong in ["correct horse battery stapler", ""] {
        let key = password(wrong).1;
        assert!(refused(open_as_sam(
            Means::Password,
            &key,
            &locked(Means::Password)
        )));
    }
}

#[test]
fn the_salt_and_the_work_change_what_a_password_gives() {
    let proof = |work| {
        let (proof, _) = from_password_for_tests(&sam(), PASSWORD, &work).unwrap();
        *proof.as_bytes()
    };
    let first = proof(SMALL);

    assert_ne!(
        proof(Work {
            salt: [8; 16],
            ..SMALL
        }),
        first
    );
    assert_ne!(proof(Work { passes: 2, ..SMALL }), first);
    assert_ne!(
        proof(Work {
            memory_kib: 16,
            ..SMALL
        }),
        first
    );
}

/// The salt that a server gives is its own choice: the same one for everyone
/// must still not give equal passwords equal values.
#[test]
fn the_user_name_changes_what_a_password_gives() {
    let values = |user_name| {
        let (proof, key) = from_password_for_tests(&user(user_name), PASSWORD, &SMALL).unwrap();
        (*proof.as_bytes(), *key.0.expose())
    };
    let (sam, alex) = (values("sam"), values("alex"));

    assert_eq!(values("sam"), sam);
    assert_ne!(alex.0, sam.0);
    assert_ne!(alex.1, sam.1);
}

#[test]
fn user_names_have_one_form() {
    let (longest, too_long) = ("é".repeat(64), "é".repeat(65));
    let taken = [
        "léa",
        "日本",
        "a.b-c_d",
        "7",
        "_sam_",
        "ольга",
        "علیرضا",
        // Another letter may carry the dot, as in no language that people know, and
        // so may an i with a mark below.
        "q\u{307}",
        "ị\u{307}lker",
        "नेहा",
        // Its own small letter, at the end of a word too.
        "οδυσσεύς",
        &longest,
    ];
    for name in taken {
        assert_eq!(user(name).as_str(), name);
    }

    let refused = [
        "",
        &too_long,
        // White space.
        "sam lee",
        " sam",
        "sam ",
        "sam\u{a0}lee",
        "sam\n",
        // Capitals: the caller settles the name first.
        "Léa",
        "samUEL",
        "Ольга",
        "ǆǅ",
        // Neither a letter nor a digit.
        "...",
        "_-_",
        "★",
        "\u{301}",
        // What the settled form has no more: the i without a dot or with a second one,
        // and what nobody sees.
        "ılker",
        "i\u{307}lker",
        "علی\u{200c}رضا",
        "sa\u{200d}m",
        "sam\u{fe0f}",
        "葛\u{e0100}城",
        "ᠠᠨ\u{180b}ᠠ",
        // What misleads.
        "sa\u{202e}m",
        "sa\u{200b}m",
        "sam\u{ad}",
        "sam\0",
    ];
    for name in refused {
        assert_eq!(UserName::parse(name), Err(NotAUserName), "{name:?}");
    }
    // Every sign of ASCII.
    for sign in (0x21..=0x7e).map(char::from) {
        let taken = sign.is_ascii_lowercase() || sign.is_ascii_digit() || "._-".contains(sign);
        assert_eq!(
            UserName::parse(&format!("sam{sign}")).is_ok(),
            taken,
            "{sign}"
        );
    }
}

#[test]
fn new_work_asks_for_the_least_and_a_new_salt() {
    let mut rng = NotRandom::default();
    let (first, second) = (Work::new(&mut rng), Work::new(&mut rng));

    assert_eq!((first.memory_kib, first.passes), (65536, 3));
    assert_ne!(first.salt, second.salt);
    assert_ne!(first.salt, [0; 16]);
}

#[test]
fn work_for_nobody_is_like_new_work_and_stays_the_same() {
    let work =
        |name: &str, secret: u8| Work::for_nobody(&user(name), &Secret::from_bytes([secret; 32]));
    let first = work("sam", 1);
    let new = Work::new(&mut NotRandom::default());

    assert_eq!(
        (first.memory_kib, first.passes),
        (new.memory_kib, new.passes)
    );
    assert_eq!(work("sam", 1), first);
    // Kept: with another salt, a new version of the server would show which names
    // nobody has.
    assert_eq!(first.salt, STORED_SALT_FOR_NOBODY);
    // Of the name, and of a secret that nobody else has.
    assert_ne!(work("samu", 1).salt, first.salt);
    assert_ne!(work("sam", 2).salt, first.salt);
    // What the secret gives for another use is not in it.
    let other = Secret::from_bytes([1; 32]).derive("sam");
    assert_ne!(first.salt, other.expose()[..16]);
}

const STORED_SALT_FOR_NOBODY: [u8; 16] = [
    84, 137, 91, 38, 240, 28, 211, 158, 153, 119, 105, 154, 218, 9, 18, 55,
];

fn with(memory_kib: u32, passes: u32) -> Work {
    Work {
        memory_kib,
        passes,
        ..SMALL
    }
}

fn refusal(work: Work) -> Option<WeakWork> {
    from_password(&sam(), PASSWORD, &work).err()
}

#[test]
fn work_that_a_server_made_too_easy_is_refused() {
    for (memory_kib, passes) in [(65535, 3), (65536, 2), (0, 0), (8, 1), (262144, 2)] {
        assert_eq!(
            refusal(with(memory_kib, passes)),
            Some(WeakWork::TooLittle),
            "{memory_kib} and {passes}"
        );
    }
}

#[test]
fn work_that_would_freeze_the_device_is_refused() {
    for (memory_kib, passes) in [(262145, 3), (65536, 13), (u32::MAX, 3), (65536, u32::MAX)] {
        assert_eq!(
            refusal(with(memory_kib, passes)),
            Some(WeakWork::TooMuch),
            "{memory_kib} and {passes}"
        );
    }
}

#[test]
fn work_at_either_limit_is_accepted() {
    for (memory_kib, passes) in [(65536, 3), (262144, 12)] {
        assert_eq!(with(memory_kib, passes).check(), Ok(()));
    }
}

/// 32 characters, of which a code is made: no I, L, O or U.
const LETTERS: &str = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

fn reads(text: &str) -> Option<String> {
    text.parse::<RecoveryCode>()
        .ok()
        .map(|code| code.to_string())
}

/// The characters of a written code, without the dashes.
fn characters(written: &str) -> Vec<char> {
    written.chars().filter(|c| *c != '-').collect()
}

/// A few codes, among them those of all zeros and all ones.
fn codes() -> Vec<RecoveryCode> {
    let mut rng = NotRandom::default();
    let mut codes: Vec<_> = (0..4).map(|_| RecoveryCode::random(&mut rng)).collect();
    codes.push(RecoveryCode(Zeroizing::new([0; 16])));
    codes.push(RecoveryCode(Zeroizing::new([0xff; 16])));
    codes
}

#[test]
fn a_recovery_code_is_written_as_seven_groups_of_four() {
    for code in codes() {
        let written = code.to_string();
        let groups: Vec<&str> = written.split('-').collect();

        assert_eq!(groups.len(), 7, "{written}");
        assert!(groups.iter().all(|group| group.len() == 4), "{written}");
        assert!(characters(&written).iter().all(|c| LETTERS.contains(*c)));
    }
}

#[test]
fn a_recovery_code_reads_back_however_it_is_typed() {
    for code in codes() {
        let written = code.to_string();
        let joined = written.replace('-', "");
        let typed = [
            written.clone(),
            written.to_lowercase(),
            written.replace('-', " "),
            format!("  {joined} -"),
            joined.replace('0', "O").replace('1', "I"),
            joined.replace('0', "o").replace('1', "l"),
            joined.replace('1', "L"),
            joined.replace('1', "i"),
        ];

        for typed in typed {
            let read: RecoveryCode = typed.parse().unwrap();
            assert_eq!(read.to_string(), written, "{typed:?}");
            assert_eq!(read.0, code.0);
        }
    }
}

/// As pasted from a note or a message, or typed where a keyboard or an editor
/// changes spaces and dashes.
#[test]
fn a_recovery_code_reads_with_any_space_or_dash() {
    let written = code().to_string();
    let spaces = [
        ' ', '\t', '\n', '\r', '\u{a0}', '\u{2009}', '\u{202f}', '\u{3000}',
    ];
    // Hyphen, the hyphen that does not break, en and em dash, and minus.
    let dashes = [
        '-', '\u{2010}', '\u{2011}', '\u{2013}', '\u{2014}', '\u{2212}',
    ];

    for between in spaces.into_iter().chain(dashes) {
        let typed = format!(
            "{between}{}{between}",
            written.replace('-', &between.to_string())
        );
        assert_eq!(reads(&typed), Some(written.clone()), "{between:?}");
    }
}

#[test]
fn a_text_that_is_no_recovery_code_is_refused() {
    let joined = code().to_string().replace('-', "");
    let short = &joined[1..];
    let others = [
        String::new(),
        short.to_owned(),
        format!("{joined}0"),
        format!("{short}U"),
        format!("{short}u"),
        format!("{short}é"),
        // Neither a space nor a dash.
        format!("{joined}\u{200b}"),
        format!("{joined}."),
        format!("{joined}_"),
    ];

    for other in others {
        assert_eq!(reads(&other), None, "{other:?}");
    }
}

#[test]
fn a_recovery_code_holds_its_bits_from_the_highest_on() {
    let mut bits = [0; 16];
    bits[0] = 0b1000_1000;
    bits[15] = 0b0000_0111;
    let written = RecoveryCode(Zeroizing::new(bits)).to_string();

    assert!(written.starts_with("H000-"), "{written}");
    // The last 3 of the 128 bits, then 2 that are always zero.
    assert_eq!(characters(&written)[25], 'W');
}

/// Each character in turn, replaced by each other one.
#[test]
fn one_wrong_character_in_a_recovery_code_is_noticed() {
    for code in codes() {
        let written = characters(&code.to_string());
        for place in 0..written.len() {
            for other in LETTERS.chars().filter(|other| *other != written[place]) {
                let mut typed = written.clone();
                typed[place] = other;
                let typed: String = typed.iter().collect();
                assert_eq!(reads(&typed), None, "{typed} at {place}");
            }
        }
    }
}

#[test]
fn two_swapped_neighbours_are_noticed() {
    for code in codes() {
        let written = characters(&code.to_string());
        for place in 1..written.len() {
            let mut typed = written.clone();
            typed.swap(place - 1, place);
            if typed != written {
                let typed: String = typed.iter().collect();
                assert_eq!(reads(&typed), None, "{typed} at {place}");
            }
        }
    }
}

/// Every pair of places and every pair of errors. What the check notices does
/// not depend on the code, as it is linear: this covers any two mistakes in any
/// code, swaps of any two characters among them.
#[test]
fn any_two_wrong_characters_are_noticed() {
    let written = symbols(&[0x5a; 16]);
    for first in 0..written.len() {
        for second in first + 1..written.len() {
            for (one, two) in (1..32).flat_map(|one| (1..32).map(move |two| (one, two))) {
                let mut typed = *written;
                typed[first] ^= one;
                typed[second] ^= two;
                assert!(from_symbols(&typed).is_err(), "{first} and {second}");
            }
        }
    }
}

#[test]
fn spare_bits_that_are_not_zero_are_refused() {
    let written = symbols(&[0x5a; 16]);
    for spare in 1..4 {
        let mut typed = *written;
        typed[25] |= spare;
        // With a check that fits, so that only the spare bits are wrong.
        let check = check(&typed[..26]);
        typed[26..].copy_from_slice(&check);

        assert!(from_symbols(&typed).is_err(), "{spare}");
    }
}

#[test]
fn secrets_are_not_printed() {
    let (proof, key) = password(PASSWORD);

    assert_eq!(format!("{proof:?}"), "Proof");
    assert_eq!(format!("{key:?}"), "UnlockKey");
    assert_eq!(format!("{:?}", code()), "RecoveryCode");
    assert!(!format!("{:?}", bundle()).contains("5, 5"));
}

#[test]
fn the_real_work_gives_the_expected_values() {
    let work = Work {
        memory_kib: 65536,
        passes: 3,
        salt: [7; 16],
    };
    let (proof, key) = from_password(&sam(), PASSWORD, &work).unwrap();

    assert_eq!(
        hex(proof.as_bytes()),
        "f622b679d36997ba0c881c7428f460638452946f6f28cabd9109035c3c573b3f"
    );
    assert_eq!(
        hex(key.0.expose()),
        "c27fbc2f2b2db0872ddda447f83302e4044e26681aaf00d2aafc2af6ed504ed2"
    );
}
