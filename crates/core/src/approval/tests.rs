//! The tests of `approval`. All randomness is fixed, and each device and the
//! server draw from one source, so that their keys differ and two codes that
//! must differ never agree by chance.

use super::*;
use crate::crypto::test_random::NotRandom;
use crate::keys::MemberSecret;
use crate::unlock::{Anchor, Place};

const SAM: u8 = 2;
const ALEX: u8 = 3;

fn id(byte: u8) -> Id {
    Id::from_bytes([byte; 16])
}

const SINCE: Place = Place {
    number: 7,
    fingerprint: [8; 32],
};

/// What Sam's known device holds.
fn bundle() -> Bundle {
    Bundle {
        household: id(1),
        member: id(SAM),
        secret: MemberSecret::from_slice(&[5; 32]).unwrap(),
        anchor: Anchor([6; 32]),
        since: SINCE,
    }
}

/// What a dishonest server would have a new device take for Sam's.
fn false_bundle(member: u8) -> Bundle {
    Bundle {
        household: id(66),
        member: id(member),
        secret: MemberSecret::from_slice(&[66; 32]).unwrap(),
        anchor: Anchor([66; 32]),
        since: SINCE,
    }
}

/// Everything up to where both devices show a code, and what went through the
/// server.
struct Met {
    device: Revealed,
    known: Checked,
    messages: [Vec<u8>; 3],
}

fn meet(rng: &mut NotRandom) -> Met {
    let (device, first) = NewDevice::start(id(SAM), rng);
    let (known, second) = KnownDevice::answer(id(SAM), &first, rng).unwrap();
    let (device, third) = device.reveal(&second).unwrap();
    let known = known.check(&third).unwrap();
    Met {
        device,
        known,
        messages: [first, second, third],
    }
}

/// The server's own part when it plays the known device.
struct FalseKnown {
    signing: Signing,
    second: Vec<u8>,
}

impl FalseKnown {
    fn new(rng: &mut NotRandom) -> Self {
        let signing = Signing::new(&Secret::random(rng));
        let second = [&[1][..], signing.public().as_bytes(), &[9; 32]].concat();
        Self { signing, second }
    }

    /// A fourth message with `bundle`, locked to the key in `third` and signed
    /// by the server for `transcript`, just as a known device would.
    fn fourth(
        &self,
        transcript: [&[u8]; 3],
        third: &[u8],
        bundle: &Bundle,
        rng: &mut NotRandom,
    ) -> Vec<u8> {
        let [first, second, last] = transcript;
        let binding = Agreed::new(id(SAM), first, second, last).binding;
        let to = ReceivingPublic::from_slice(&third[1..third.len() - 32]).unwrap();
        let locked = crypto::lock_to(&to, LOCK_PURPOSE, &binding, &bundle.to_bytes(), rng).unwrap();
        let signature = self
            .signing
            .sign(SIGNATURE_PURPOSE, &[&binding[..], &locked].concat());
        [&[1][..], signature.as_bytes(), &locked].concat()
    }
}

/// Cut, lengthened, emptied and of another format.
fn spoilt(message: &[u8]) -> [Vec<u8>; 5] {
    let mut other_format = message.to_vec();
    other_format[0] = 2;
    [
        Vec::new(),
        vec![1],
        message[..message.len() - 1].to_vec(),
        [message, &[0]].concat(),
        other_format,
    ]
}

#[test]
fn both_devices_show_the_same_code_and_the_bundle_arrives() {
    let mut rng = NotRandom::default();
    let Met { device, known, .. } = meet(&mut rng);

    assert_eq!(device.code(), known.code());

    let fourth = known.approve(&bundle(), &mut rng).unwrap();
    let got = device.confirm().finish(&fourth).unwrap();

    assert_eq!(got.household, id(1));
    assert_eq!(got.member, id(SAM));
    assert_eq!(got.secret.to_bytes(), &[5; 32]);
    assert_eq!(got.anchor, Anchor([6; 32]));
    assert_eq!(got.since, SINCE);
}

#[test]
fn a_swapped_public_key_gives_different_codes() {
    let mut rng = NotRandom::default();
    // Only message 2 is swapped.
    let (device, first) = NewDevice::start(id(SAM), &mut rng);
    let (known, _) = KnownDevice::answer(id(SAM), &first, &mut rng).unwrap();
    let server = FalseKnown::new(&mut rng);
    let (device, third) = device.reveal(&server.second).unwrap();
    let known = known.check(&third).unwrap();

    assert_ne!(device.code(), known.code());

    // A whole false new device, towards the known one.
    let (device, _) = NewDevice::start(id(SAM), &mut rng);
    let (other, first) = NewDevice::start(id(SAM), &mut rng);
    let (known, second) = KnownDevice::answer(id(SAM), &first, &mut rng).unwrap();
    let (device, _) = device.reveal(&second).unwrap();
    let (_, third) = other.reveal(&second).unwrap();
    let known = known.check(&third).unwrap();

    assert_ne!(device.code(), known.code());
}

#[test]
fn a_new_device_cannot_change_its_key_after_message_one() {
    let mut rng = NotRandom::default();
    // The server keeps the first message and swaps only the third, for one
    // with another key, then for one with other random bytes.
    let (device, first) = NewDevice::start(id(SAM), &mut rng);
    let (other, _) = NewDevice::start(id(SAM), &mut rng);
    let server = FalseKnown::new(&mut rng);
    let (_, third) = device.reveal(&server.second).unwrap();
    let (_, others) = other.reveal(&server.second).unwrap();
    let mut other_random = third.clone();
    *other_random.last_mut().unwrap() ^= 1;

    for swapped in [others, other_random] {
        let (known, _) = KnownDevice::answer(id(SAM), &first, &mut rng).unwrap();
        assert!(known.check(&swapped).is_err());
    }
}

#[test]
fn a_dishonest_server_between_the_devices_shows_two_codes() {
    let mut rng = NotRandom::default();
    // The known device first: the server commits to its own key towards it
    // before it can know the known device's values, then answers the new
    // device, whose key is still hidden.
    let (device, _first) = NewDevice::start(id(SAM), &mut rng);
    let (pretender, committed) = NewDevice::start(id(SAM), &mut rng);
    let (known, known_second) = KnownDevice::answer(id(SAM), &committed, &mut rng).unwrap();
    let server = FalseKnown::new(&mut rng);
    let (device, _third) = device.reveal(&server.second).unwrap();
    let (_, pretended) = pretender.reveal(&known_second).unwrap();
    let known = known.check(&pretended).unwrap();

    assert_ne!(device.code(), known.code());

    // The new device first: the server sees its key and code, and only then
    // picks what it commits to, without the known device's values.
    let (device, _first) = NewDevice::start(id(SAM), &mut rng);
    let server = FalseKnown::new(&mut rng);
    let (device, _third) = device.reveal(&server.second).unwrap();
    let (pretender, committed) = NewDevice::start(id(SAM), &mut rng);
    let (known, known_second) = KnownDevice::answer(id(SAM), &committed, &mut rng).unwrap();
    let (_, pretended) = pretender.reveal(&known_second).unwrap();
    let known = known.check(&pretended).unwrap();

    assert_ne!(device.code(), known.code());
}

#[test]
fn a_server_that_plays_the_known_device_gets_nothing_without_a_confirmation() {
    let mut rng = NotRandom::default();
    let (device, first) = NewDevice::start(id(SAM), &mut rng);
    let server = FalseKnown::new(&mut rng);
    let (device, third) = device.reveal(&server.second).unwrap();
    let transcript = [&first[..], &server.second, &third];
    let fourth = server.fourth(transcript, &third, &false_bundle(SAM), &mut rng);
    // The person's known device, if it is asked at all, shows other digits.
    let (known, _) = KnownDevice::answer(id(SAM), &first, &mut rng).unwrap();
    assert_ne!(device.code(), known.check(&third).unwrap().code());

    // Only `Confirmed` takes a fourth message, and only the person makes one:
    // confirming digits that differ is all that lets the server in.
    let got = device.confirm().finish(&fourth).unwrap();

    assert_eq!(got.anchor, Anchor([66; 32]));
}

/// Every answer is a new try at the digits of a new device that has shown
/// them, so a device must answer only when its person asks it to.
#[test]
fn two_answers_to_one_first_message_give_different_codes() {
    let mut rng = NotRandom::default();
    // The server's own first message, sent to the known device twice. Message
    // 3 does not depend on the answer, so it serves for both.
    let (pretender, first) = NewDevice::start(id(SAM), &mut rng);
    let (known, second) = KnownDevice::answer(id(SAM), &first, &mut rng).unwrap();
    let (again, _) = KnownDevice::answer(id(SAM), &first, &mut rng).unwrap();
    let (_, third) = pretender.reveal(&second).unwrap();

    let code = known.check(&third).unwrap().code();

    assert_ne!(code, again.check(&third).unwrap().code());
}

/// A change of what the digits are made of, or of a message, shows here.
#[test]
fn one_exchange_keeps_its_code_and_messages() {
    let mut rng = NotRandom::default();
    let Met {
        known,
        messages: [first, second, third],
        ..
    } = meet(&mut rng);
    let code = known.code().to_string();
    let fourth = known.approve(&bundle(), &mut rng).unwrap();
    let messages = [first, second, third, fourth].concat();
    let named: String = crypto::fingerprint("test", &messages)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();

    assert_eq!(code, "427 758");
    assert_eq!(
        named,
        "2beeb936c4143c5242086b97942bf709df3b3412da9a922466dfeb871518cc39"
    );
}

#[test]
fn a_bundle_from_someone_else_is_refused() {
    let mut rng = NotRandom::default();
    // Locked to the right key and for the right exchange, by another sender.
    let Met {
        device,
        messages: [first, second, third],
        ..
    } = meet(&mut rng);
    let server = FalseKnown::new(&mut rng);
    let transcript = [&first[..], &second, &third];
    let fourth = server.fourth(transcript, &third, &false_bundle(SAM), &mut rng);

    assert!(device.confirm().finish(&fourth).is_err());

    // What a known device sent in another exchange.
    let earlier = meet(&mut rng);
    let fourth = earlier.known.approve(&bundle(), &mut rng).unwrap();
    let Met { device, .. } = meet(&mut rng);

    assert!(device.confirm().finish(&fourth).is_err());
}

#[test]
fn a_bundle_of_another_member_is_neither_sent_nor_taken() {
    let mut rng = NotRandom::default();
    let Met { known, .. } = meet(&mut rng);
    assert!(known.approve(&false_bundle(ALEX), &mut rng).is_err());

    // From a sender that the new device takes for the known one.
    let (device, first) = NewDevice::start(id(SAM), &mut rng);
    let server = FalseKnown::new(&mut rng);
    let (device, third) = device.reveal(&server.second).unwrap();
    let transcript = [&first[..], &server.second, &third];
    let fourth = server.fourth(transcript, &third, &false_bundle(ALEX), &mut rng);

    assert!(device.confirm().finish(&fourth).is_err());
}

#[test]
fn devices_of_two_members_show_different_codes() {
    let mut rng = NotRandom::default();
    let (device, first) = NewDevice::start(id(SAM), &mut rng);
    let (known, second) = KnownDevice::answer(id(ALEX), &first, &mut rng).unwrap();
    let (device, third) = device.reveal(&second).unwrap();

    assert_ne!(device.code(), known.check(&third).unwrap().code());
}

/// Twice, and a step before its turn, do not compile: see the examples in the
/// module's comment. What is left is a message given at another step.
#[test]
fn nothing_can_be_done_twice_or_out_of_order() {
    let mut rng = NotRandom::default();
    let Met {
        known,
        messages: [first, second, third],
        ..
    } = meet(&mut rng);
    let fourth = known.approve(&bundle(), &mut rng).unwrap();
    let messages = [&first, &second, &third, &fourth];

    for (place, message) in messages.iter().enumerate() {
        if place != 0 {
            assert!(KnownDevice::answer(id(SAM), message, &mut rng).is_err());
        }
        if place != 1 {
            let (device, _) = NewDevice::start(id(SAM), &mut rng);
            assert!(device.reveal(message).is_err());
        }
        if place != 2 {
            let (known, _) = KnownDevice::answer(id(SAM), &first, &mut rng).unwrap();
            assert!(known.check(message).is_err());
        }
        if place != 3 {
            let Met { device, .. } = meet(&mut rng);
            assert!(device.confirm().finish(message).is_err());
        }
    }
}

#[test]
fn a_message_that_is_not_exact_is_refused() {
    // Each run draws the same, so the states and messages are the same.
    let run = || {
        let mut rng = NotRandom::default();
        let met = meet(&mut rng);
        (met, rng)
    };
    let (met, mut rng) = run();
    let [first, second, third] = met.messages;
    let fourth = met.known.approve(&bundle(), &mut rng).unwrap();

    for message in spoilt(&first) {
        assert!(KnownDevice::answer(id(SAM), &message, &mut rng).is_err());
    }
    for message in spoilt(&second) {
        let (device, _) = NewDevice::start(id(SAM), &mut rng);
        assert!(device.reveal(&message).is_err());
    }
    for message in spoilt(&third) {
        let (known, _) = KnownDevice::answer(id(SAM), &first, &mut rng).unwrap();
        assert!(known.check(&message).is_err());
    }
    for message in spoilt(&fourth) {
        let (met, _) = run();
        assert!(met.device.confirm().finish(&message).is_err());
    }
    // The message itself is taken, so the refusals above are for the change.
    assert!(run().0.device.confirm().finish(&fourth).is_ok());
}

#[test]
fn a_code_keeps_its_zeros_in_front() {
    for (number, written) in [(0, "000 000"), (42, "000 042"), (1_002, "001 002")] {
        assert_eq!(Code(number).to_string(), written);
    }
    assert_eq!(Code(999_999).to_string(), "999 999");
}
