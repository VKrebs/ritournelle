//! Published test values for every building block, with the settings used here.
//! Compiled for the tests, and for the browser test, which checks the same
//! values in WebAssembly.

use getrandom::SysRng;
use rand_core::UnwrapErr;
#[cfg(feature = "vectors")]
use {
    crate::device::Kept,
    crate::wire::{Everything, Message, Submitted},
    crate::{Id, Profile, Wanted},
};

use crate::crypto::{
    Argon2idInput, Receiving, Secret, Signing, argon2id, hkdf_sha256, hpke_open, lock_to, open,
    seal, unlock, verify, verify_classic, verify_quantum, xchacha_seal,
};

/// Each published value by name, and whether this build reproduces it.
pub fn check() -> Vec<(&'static str, bool)> {
    vec![
        ("XChaCha20-Poly1305", xchacha()),
        ("Argon2id", argon()),
        ("HKDF-SHA-256", hkdf()),
        ("Ed25519, test 1", ed25519(&ED25519_TEST_1)),
        ("Ed25519, test 2", ed25519(&ED25519_TEST_2)),
        ("Ed25519, test 3", ed25519(&ED25519_TEST_3)),
        ("ML-DSA-65", mldsa65()),
        ("HPKE, X-Wing", xwing()),
    ]
}

/// One round of sealing, signing and locking with the randomness of the system,
/// which in a browser is its own.
pub fn round_with_real_randomness() -> bool {
    let rng = &mut UnwrapErr(SysRng);
    let (key, receiver) = (Secret::random(rng), Receiving::new(&Secret::random(rng)));
    let signer = Signing::new(&Secret::random(rng));
    let (purpose, about, content) = ("ritournelle/v1/check", b"about", b"content");

    let sealed = seal(&key, purpose, about, content, rng);
    let opened = open(&key, purpose, about, &sealed);
    let signature = signer.sign(purpose, content);
    let verified = verify(&signer.public(), purpose, content, &signature);
    let unlocked = lock_to(&receiver.public(), purpose, about, content, rng)
        .map(|locked| unlock(&receiver, purpose, about, &locked));

    sealed != seal(&key, purpose, about, content, rng)
        && opened.is_ok_and(|opened| opened.as_slice() == content)
        && verified.is_ok()
        && matches!(unlocked, Ok(Ok(unlocked)) if unlocked.as_slice() == content)
}

/// The message that adds a member by name, for a device that keeps this. `None` if it
/// cannot be made.
#[cfg(feature = "vectors")]
pub fn add_a_member(kept: &[u8], everything: &[u8], name: &str) -> Option<Vec<u8>> {
    let rng = &mut UnwrapErr(SysRng);
    let everything = Everything::from_bytes(everything).ok()?;
    let (opened, kept) = Kept::from_bytes(kept).ok()?.open(&everything).ok()?;
    let name = name.to_owned();
    let wanted = Wanted::Add {
        member: Id::random(rng),
        profile: Profile { name },
    };
    let (roster, keys, bundle) = (&opened.roster, &opened.keys, &kept.bundle);
    // The time counts only for invitations.
    let change = Submitted::make(roster, keys, bundle.member, &bundle.secret, &wanted, 0, rng);
    Some(change.ok()?.to_bytes())
}

/// Keys for the browser test to time, and what is done with them.
pub struct Timed {
    signer: Signing,
    receiver: Receiving,
}

impl Default for Timed {
    fn default() -> Self {
        let rng = &mut UnwrapErr(SysRng);
        Self {
            signer: Signing::new(&Secret::random(rng)),
            receiver: Receiving::new(&Secret::random(rng)),
        }
    }
}

impl Timed {
    pub fn sign_and_verify(&self) -> bool {
        let signature = self.signer.sign("ritournelle/v1/check", b"content");
        let public = self.signer.public();
        verify(&public, "ritournelle/v1/check", b"content", &signature).is_ok()
    }

    pub fn lock_and_unlock(&self) -> bool {
        let rng = &mut UnwrapErr(SysRng);
        let (purpose, to) = ("ritournelle/v1/check", self.receiver.public());
        let locked = lock_to(&to, purpose, b"about", b"content", rng);
        locked.is_ok_and(|locked| unlock(&self.receiver, purpose, b"about", &locked).is_ok())
    }
}

/// The bytes of a value written in hexadecimal, spaces ignored.
fn hex(text: &str) -> Vec<u8> {
    let digits: Vec<u32> = text.chars().filter_map(|c| c.to_digit(16)).collect();
    digits
        .chunks(2)
        .map(|pair| pair.iter().fold(0, |byte, digit| byte << 4 | *digit as u8))
        .collect()
}

fn array<const N: usize>(text: &str) -> Option<[u8; N]> {
    hex(text).try_into().ok()
}

/// draft-irtf-cfrg-xchacha, A.3.1. Copied from `chacha20poly1305` 0.11.0,
/// `tests/lib.rs`, module `xchacha20`.
fn xchacha() -> bool {
    let key = array("808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f");
    let nonce = array("404142434445464748494a4b4c4d4e4f5051525354555657");
    let aad = hex("50515253c0c1c2c3c4c5c6c7");
    let content = b"Ladies and Gentlemen of the class of '99: \
        If I could offer you only one tip for the future, sunscreen would be it.";
    // The ciphertext, then the tag.
    let sealed = hex("
        bd6d179d3e83d43b9576579493c0e939572a1700252bfaccbed2902c21396cbb
        731c7f1b0b4aa6440bf3a82f4eda7e39ae64c6708c54c216cb96b72e1213b452
        2f8c9ba40db5d945b11b69b982c1bb9e3f3fac2bc369488f76b2383565d3fff9
        21f9664c97637da9768812f615c68b13b52e
        c0875924c1c7987947deafd8780acf49");
    match (key, nonce) {
        (Some(key), Some(nonce)) => xchacha_seal(&key, &nonce, &aad, content) == sealed,
        _ => false,
    }
}

/// RFC 9106, 5.3 (Argon2id, version 0x13). Copied from `argon2` 0.6.0,
/// `tests/kat.rs`, `argon2id_v0x13`.
fn argon() -> bool {
    let tag = hex("
        0d640df58d78766c08c037a34a8b53c9
        d01ef0452d75b65eb52520e96b01e659");
    let input = Argon2idInput {
        password: &[0x01; 32],
        salt: &[0x02; 16],
        secret: &[0x03; 8],
        data: &[0x04; 12],
        memory_kib: 32,
        passes: 3,
        lanes: 4,
    };
    let mut out = [0; 32];
    argon2id(&input, &mut out).is_some() && out.as_slice() == tag
}

/// RFC 5869, A.1. Copied from `hkdf` 0.13.0, `tests/data/rfc5869_sha256.blb`.
fn hkdf() -> bool {
    let ikm = [0x0b; 22];
    let salt = hex("000102030405060708090a0b0c");
    let info = hex("f0f1f2f3f4f5f6f7f8f9");
    let okm = hex("
        3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf
        34007208d5b887185865");
    let mut out = [0; 42];
    hkdf_sha256(Some(&salt), &ikm, &info, &mut out).is_some() && out.as_slice() == okm
}

struct Ed25519 {
    seed: &'static str,
    public: &'static str,
    message: &'static str,
    signature: &'static str,
}

// RFC 8032, 7.1, tests 1 to 3. Copied from `pyca/cryptography`,
// `vectors/cryptography_vectors/asymmetric/Ed25519/sign.input`.

const ED25519_TEST_1: Ed25519 = Ed25519 {
    seed: "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60",
    public: "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a",
    message: "",
    signature: "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155\
                5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b",
};

const ED25519_TEST_2: Ed25519 = Ed25519 {
    seed: "4ccd089b28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6fb",
    public: "3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c",
    message: "72",
    signature: "92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da\
                085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00",
};

const ED25519_TEST_3: Ed25519 = Ed25519 {
    seed: "c5aa8df43f9f837bedb7442f31dcb7b166d38535076f094b85ce3a2e0b4458f7",
    public: "fc51cd8e6218a1a38da47ed00230f0580816ed13ba3303ac5deb911548908025",
    message: "af82",
    signature: "6291d657deec24024827e69c3abe01a30ce548a284743a445e3680d7db5ac3ac\
                18ff9b538d16f290ae67f760984dc6594a7c15e9716ed28dc027beceea1ec40a",
};

fn ed25519(vector: &Ed25519) -> bool {
    let seed = array(vector.seed);
    let public = array::<32>(vector.public);
    let signature = array(vector.signature);
    let (Some(seed), Some(public), Some(signature)) = (seed, public, signature) else {
        return false;
    };
    let message = hex(vector.message);
    let signing = Signing::from_seeds(&seed, &seed);
    signing.public().as_bytes().starts_with(&public)
        && signing.sign_classic(&message) == signature
        && verify_classic(&public, &message, &signature).is_ok()
}

/// ML-DSA-65, deterministic, with an empty context. Copied from
/// `C2SP/wycheproof`, `testvectors_v1/mldsa_65_sign_seed_test.json`, tcId 1.
fn mldsa65() -> bool {
    // The seed is 32 times the byte 0x2a, and the message "Hello world".
    let seed = [0x2a; 32];
    let public = hex(include_str!("vectors/mldsa65-public.hex"));
    let signature = hex(include_str!("vectors/mldsa65-signature.hex"));
    let message = hex("48656c6c6f20776f726c64");
    let signing = Signing::from_seeds(&seed, &seed);
    signing.public().as_bytes().ends_with(&public)
        && signing.sign_quantum(&message) == signature
        && verify_quantum(&public, &message, &signature).is_ok()
}

/// The first message of HPKE in base mode with X-Wing (KEM 0x647a), HKDF-SHA256
/// and ChaCha20-Poly1305. Copied from `hpkewg/hpke-pq`, the test vectors of
/// draft-ietf-hpke-pq.
fn xwing() -> bool {
    let private = array("b6bfa0299b955e85224df2e468f29eeab377ff3b96d4462b39447a22d32b91be");
    let public = hex(include_str!("vectors/xwing-public.hex"));
    let encapsulated = hex(include_str!("vectors/xwing-encapsulated.hex"));
    let info =
        hex("34663634363532303666366532303631323034373732363536333639363136653230353537323665");
    let aad = hex("436f756e742d30");
    let plain = hex(
        "3432363536313735373437393230363937333230373437323735373436383263\
         3230373437323735373436383230363236353631373537343739",
    );
    let content = hex(
        "a4ab74475a498ed725f685421f67c09a4783fe76f67bd251e1e73db8eb1452dfad4df3c645\
         3f7edecc7bb055dde561e2efd54d73a3d4f1f2f02eac90ba1e9b84ded66d43aee6393524db",
    );
    let Some(private) = private else {
        return false;
    };
    let with = Receiving::from_private(&private);
    let opened = hpke_open(&with, &encapsulated, &info, &aad, &content);
    with.public().as_bytes() == public && opened.is_ok_and(|opened| *opened == plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_published_value_is_reproduced() {
        let names = [
            "XChaCha20-Poly1305",
            "Argon2id",
            "HKDF-SHA-256",
            "Ed25519, test 1",
            "Ed25519, test 2",
            "Ed25519, test 3",
            "ML-DSA-65",
            "HPKE, X-Wing",
        ];
        assert_eq!(check(), names.map(|name| (name, true)));
    }

    #[test]
    fn what_the_browser_times_works() {
        let timed = Timed::default();
        assert!(timed.sign_and_verify() && timed.lock_and_unlock());
    }

    #[test]
    fn sealing_signing_and_locking_work_with_real_randomness() {
        assert!(round_with_real_randomness());
    }
}
