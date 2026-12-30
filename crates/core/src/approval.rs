//! Handing a member's keys to a new device, from one that the member already
//! uses, through a server that may be dishonest.
//!
//! | # | From | Content |
//! |---|---|---|
//! | 1 | New device | Fingerprint of its public key and 32 random bytes |
//! | 2 | Known device | A public key to check signatures with, and 32 random bytes |
//! | 3 | New device | Its public key and the random bytes of message 1 |
//! | 4 | Known device | The bundle, locked to the new device and signed |
//!
//! Both devices then show 6 digits made from the member and messages 1 to 3.
//!
//! **What the person must do:** compare the digits on both screens, and confirm
//! on both devices only if they are the same, refusing if they differ. On the
//! known device, confirming sends the keys. On the new one, it lets it take
//! them: without that, a server that plays the known device could give it keys
//! of its own.
//!
//! **What the server can still do:** stop the approval, or stand between the
//! devices and hope that both show the same digits. That is one chance in a
//! million for each exchange that a device takes part in, and each `start` and
//! each `answer` is such a try. The server can have the new device show its
//! digits and then ask the known one again and again, until an answer gives the
//! same, with nothing on any screen meanwhile.
//!
//! **So the devices limit the tries**, as the server cannot be trusted to: a
//! device takes part only once for each tap of the person, in one exchange at a
//! time, never by itself, on a timer, after a reload or as a retry, and drops
//! the exchange after a few minutes by its own clock. These rules are for the
//! caller to keep: nothing here can tell a tap from a request of the server.
//! Limits on the server's addresses only keep other people out.
//!
//! **Why the new device commits first:** with message 1 it is bound to its key
//! before it sees anything of the other side. So whoever stands between has to
//! choose their own values without knowing what the digits will be, and within
//! one exchange cannot try keys until two codes agree. A new exchange is a new
//! try.
//!
//! Each step uses up the one before, so none is done twice or before its turn.
//! Nothing is stored: a device that is reloaded starts again.
//!
//! ```
//! # use ritournelle_core::approval::{Confirmed, Revealed};
//! fn taken(device: Revealed, fourth: &[u8]) {
//!     let _ = device.confirm().finish(fourth);
//! }
//! ```
//!
//! The new device takes no keys before the person has confirmed on it:
//!
//! ```compile_fail,E0599
//! # use ritournelle_core::approval::Revealed;
//! fn unconfirmed(device: Revealed, fourth: &[u8]) {
//!     let _ = device.finish(fourth);
//! }
//! ```
//!
//! The known device sends none before it has checked message 3:
//!
//! ```compile_fail,E0599
//! # use ritournelle_core::approval::KnownDevice;
//! # use ritournelle_core::unlock::Bundle;
//! fn unchecked(known: KnownDevice, bundle: &Bundle, rng: &mut impl rand_core::CryptoRng) {
//!     let _ = known.approve(bundle, rng);
//! }
//! ```
//!
//! And no step is done twice:
//!
//! ```compile_fail,E0382
//! # use ritournelle_core::approval::NewDevice;
//! fn twice(device: NewDevice, second: &[u8]) {
//!     let _ = device.reveal(second);
//!     let _ = device.reveal(second);
//! }
//! ```

use std::fmt;

use rand_core::CryptoRng;

use crate::Id;
use crate::crypto::{
    self, Receiving, ReceivingPublic, Secret, Signature, Signing, SigningPublic, Unreadable,
};
use crate::unlock::{self, Bundle};

/// The number that every message begins with.
const FORMAT: u8 = 1;

const COMMITMENT_PURPOSE: &str = "ritournelle/v1/approval-commitment";
const TRANSCRIPT_PURPOSE: &str = "ritournelle/v1/approval-transcript";
const CODE_PURPOSE: &str = "ritournelle/v1/approval-code";
const LOCK_PURPOSE: &str = "ritournelle/v1/approval-lock";
const SIGNATURE_PURPOSE: &str = "ritournelle/v1/approval-signature";

/// The bytes of a locked bundle, at the end of message 4.
const LOCKED: usize = crypto::locked_length(unlock::CONTENT);

/// The 6 digits that both devices show, for the person to compare.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Code(u32);

/// What a device has once messages 1 to 3 are known to it.
struct Agreed {
    /// Names everything exchanged. Message 4 is locked and signed for it.
    binding: [u8; 32],
    code: Code,
}

/// The new device, before it has seen anything of the known one.
pub struct NewDevice {
    member: Id,
    keys: Receiving,
    random: [u8; 32],
    first: Vec<u8>,
}

/// The new device once it has sent its key. It shows the code.
pub struct Revealed {
    member: Id,
    keys: Receiving,
    sender: SigningPublic,
    agreed: Agreed,
}

/// The new device once the person has said on it that the digits match.
pub struct Confirmed(Revealed);

/// The known device, waiting for the new one's key.
pub struct KnownDevice {
    member: Id,
    signing: Signing,
    first: Vec<u8>,
    second: Vec<u8>,
}

/// The known device once the key is the one committed to. It shows the code.
pub struct Checked {
    member: Id,
    signing: Signing,
    to: ReceivingPublic,
    agreed: Agreed,
}

impl NewDevice {
    /// Asks for the keys of `member`. Gives message 1.
    ///
    /// Only for a tap of the person on this device, once for each, with no other
    /// exchange open: each call is a try for whoever stands between.
    pub fn start(member: Id, rng: &mut impl CryptoRng) -> (NewDevice, Vec<u8>) {
        let keys = Receiving::new(&Secret::random(rng));
        let random = random_bytes(rng);
        let commitment = commitment(&keys.public(), &random);
        let first = message(&[&commitment]);
        let device = NewDevice {
            member,
            keys,
            random,
            first: first.clone(),
        };
        (device, first)
    }

    /// Takes message 2 and gives message 3.
    pub fn reveal(self, second: &[u8]) -> Result<(Revealed, Vec<u8>), Unreadable> {
        let (sender, _random) = body(second)?.split_last_chunk::<32>().ok_or(Unreadable)?;
        let sender = SigningPublic::from_slice(sender)?;
        let third = message(&[self.keys.public().as_bytes(), &self.random]);
        let revealed = Revealed {
            member: self.member,
            agreed: Agreed::new(self.member, &self.first, second, &third),
            keys: self.keys,
            sender,
        };
        Ok((revealed, third))
    }
}

impl Revealed {
    pub fn code(&self) -> Code {
        self.agreed.code
    }

    /// Only for when the person says, on this device, that the known one shows
    /// the same digits.
    pub fn confirm(self) -> Confirmed {
        Confirmed(self)
    }
}

impl Confirmed {
    /// Takes message 4 and gives the member's keys.
    pub fn finish(self, fourth: &[u8]) -> Result<Bundle, Unreadable> {
        let device = self.0;
        let binding = &device.agreed.binding;
        let (signature, locked) = body(fourth)?
            .split_last_chunk::<LOCKED>()
            .ok_or(Unreadable)?;
        let signature = Signature::from_slice(signature)?;
        let signed = [&binding[..], locked].concat();
        // Before it is opened: anyone can lock something to a public key.
        crypto::verify(&device.sender, SIGNATURE_PURPOSE, &signed, &signature)?;
        let content = crypto::unlock(&device.keys, LOCK_PURPOSE, binding, locked)?;
        let bundle = Bundle::from_slice(&content)?;
        if bundle.member != device.member {
            return Err(Unreadable);
        }
        Ok(bundle)
    }
}

impl KnownDevice {
    /// Takes message 1 for `member`, whose keys this device holds, and gives
    /// message 2.
    ///
    /// Only for a tap of the person on this device, once for each, with no other
    /// exchange open, never because a request has arrived: each call is a try
    /// for whoever stands between.
    pub fn answer(
        member: Id,
        first: &[u8],
        rng: &mut impl CryptoRng,
    ) -> Result<(KnownDevice, Vec<u8>), Unreadable> {
        if body(first)?.len() != 32 {
            return Err(Unreadable);
        }
        let signing = Signing::new(&Secret::random(rng));
        let second = message(&[signing.public().as_bytes(), &random_bytes(rng)]);
        let known = KnownDevice {
            member,
            signing,
            first: first.to_vec(),
            second: second.clone(),
        };
        Ok((known, second))
    }

    /// Takes message 3, which must be what message 1 committed to.
    pub fn check(self, third: &[u8]) -> Result<Checked, Unreadable> {
        let (to, random) = body(third)?.split_last_chunk::<32>().ok_or(Unreadable)?;
        let to = ReceivingPublic::from_slice(to)?;
        // Fingerprints are public, so comparing them this way gives nothing away.
        if body(&self.first)? != commitment(&to, random) {
            return Err(Unreadable);
        }
        Ok(Checked {
            member: self.member,
            agreed: Agreed::new(self.member, &self.first, &self.second, third),
            signing: self.signing,
            to,
        })
    }
}

impl Checked {
    pub fn code(&self) -> Code {
        self.agreed.code
    }

    /// Only for when the person says, on this device, that the new one shows
    /// the same digits. Gives message 4.
    pub fn approve(self, bundle: &Bundle, rng: &mut impl CryptoRng) -> Result<Vec<u8>, Unreadable> {
        if bundle.member != self.member {
            return Err(Unreadable);
        }
        let binding = &self.agreed.binding;
        let content = bundle.to_bytes();
        let locked = crypto::lock_to(&self.to, LOCK_PURPOSE, binding, &content, rng)
            .map_err(|_| Unreadable)?;
        let signed = [&binding[..], &locked].concat();
        let signature = self.signing.sign(SIGNATURE_PURPOSE, &signed);
        Ok(message(&[signature.as_bytes(), &locked]))
    }
}

impl Agreed {
    fn new(member: Id, first: &[u8], second: &[u8], third: &[u8]) -> Self {
        // Each part has one length, which its reader has checked, so that none
        // runs into the next.
        let transcript = [&member.as_bytes()[..], first, second, third].concat();
        let code = crypto::fingerprint(CODE_PURPOSE, &transcript);
        let mut number = [0; 8];
        number.copy_from_slice(&code[..8]);
        // 64 bits are so many times a million that no code is noticeably more
        // likely than another.
        let digits = u64::from_be_bytes(number) % 1_000_000;
        Self {
            binding: crypto::fingerprint(TRANSCRIPT_PURPOSE, &transcript),
            code: Code(digits as u32),
        }
    }
}

/// What binds the new device to its key. The random bytes have one length.
fn commitment(public: &ReceivingPublic, random: &[u8; 32]) -> [u8; 32] {
    let content = [public.as_bytes(), random].concat();
    crypto::fingerprint(COMMITMENT_PURPOSE, &content)
}

fn random_bytes(rng: &mut impl CryptoRng) -> [u8; 32] {
    let mut bytes = [0; 32];
    rng.fill_bytes(&mut bytes);
    bytes
}

fn message(parts: &[&[u8]]) -> Vec<u8> {
    [&[FORMAT][..], &parts.concat()].concat()
}

/// What follows the format number.
fn body(message: &[u8]) -> Result<&[u8], Unreadable> {
    match message {
        [FORMAT, body @ ..] => Ok(body),
        _ => Err(Unreadable),
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:03} {:03}", self.0 / 1000, self.0 % 1000)
    }
}

#[cfg(test)]
mod tests;
