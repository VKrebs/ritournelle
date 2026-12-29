//! Published test values for every building block, with the settings used here.
//! Compiled for the tests, and for the browser test, which checks the same
//! values in WebAssembly.

use getrandom::SysRng;
use rand_core::UnwrapErr;

use crate::crypto::{
    Argon2idInput, Receiving, Secret, Signing, argon2id, hkdf_sha256, hpke_open, lock_to, open,
    seal, unlock, verify_message, xchacha_seal,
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
        ("HPKE, base mode", hpke(&BASE)),
        ("HPKE, auth mode", hpke(&AUTH)),
    ]
}

/// One round of sealing and locking with the randomness of the system, which in
/// a browser is its own.
pub fn round_with_real_randomness() -> bool {
    let rng = &mut UnwrapErr(SysRng);
    let (key, receiver) = (Secret::random(rng), Receiving::new(&Secret::random(rng)));
    let sender = Receiving::new(&Secret::random(rng));
    let (purpose, about, content) = ("ritournelle/v1/check", b"about", b"content");

    let sealed = seal(&key, purpose, about, content, rng);
    let opened = open(&key, purpose, about, &sealed);
    let to = receiver.public();
    let unlocked = lock_to(&to, Some(&sender), purpose, about, content, rng)
        .map(|locked| unlock(&receiver, Some(&sender.public()), purpose, about, &locked));

    sealed != seal(&key, purpose, about, content, rng)
        && opened.is_ok_and(|opened| opened.as_slice() == content)
        && matches!(unlocked, Ok(Ok(unlocked)) if unlocked.as_slice() == content)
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
    let public = array(vector.public);
    let signature = array(vector.signature);
    let (Some(seed), Some(public), Some(signature)) = (seed, public, signature) else {
        return false;
    };
    let message = hex(vector.message);
    let signing = Signing::from_seed(&seed);
    signing.public() == public
        && signing.sign_message(&message) == signature
        && verify_message(&public, &message, &signature).is_ok()
}

/// The first message of an HPKE exchange.
struct Hpke {
    private: &'static str,
    public: &'static str,
    sender: Option<&'static str>,
    encapped: &'static str,
    content: &'static str,
}

// RFC 9180, A.2 (X25519, HKDF-SHA256, ChaCha20-Poly1305). Copied from the
// authors' `test-vectors.json`. Both modes have the same text, `aad` and `info`.
const INFO: &str = "4f6465206f6e2061204772656369616e2055726e";
const AAD: &str = "436f756e742d30";
const PLAIN: &str = "4265617574792069732074727574682c20747275746820626561757479";

/// A.2.1, base mode.
const BASE: Hpke = Hpke {
    private: "8057991eef8f1f1af18f4a9491d16a1ce333f695d4db8e38da75975c4478e0fb",
    public: "4310ee97d88cc1f088a5576c77ab0cf5c3ac797f3d95139c6c84b5429c59662a",
    sender: None,
    encapped: "1afa08d3dec047a643885163f1180476fa7ddb54c6a8029ea33f95796bf2ac4a",
    content: "1c5250d8034ec2b784ba2cfd69dbdb8af406cfe3ff938e131f0def8c8b60b4db\
              21993c62ce81883d2dd1b51a28",
};

/// A.2.3, auth mode.
const AUTH: Hpke = Hpke {
    private: "3ca22a6d1cda1bb9480949ec5329d3bf0b080ca4c45879c95eddb55c70b80b82",
    public: "1a478716d63cb2e16786ee93004486dc151e988b34b475043d3e0175bdb01c44",
    sender: Some("f0f4f9e96c54aeed3f323de8534fffd7e0577e4ce269896716bcb95643c8712b"),
    encapped: "f7674cc8cd7baa5872d1f33dbaffe3314239f6197ddf5ded1746760bfc847e0e",
    content: "ab1a13c9d4f01a87ec3440dbd756e2677bd2ecf9df0ce7ed73869b98e00c09be\
              111cb9fdf077347aeb88e61bdf",
};

fn hpke(vector: &Hpke) -> bool {
    let Some(with) = array(vector.private).and_then(|private| Receiving::from_private(&private))
    else {
        return false;
    };
    let sender = match vector.sender {
        None => None,
        Some(sender) => match array(sender) {
            Some(sender) => Some(sender),
            None => return false,
        },
    };
    let opened = hpke_open(
        &with,
        sender.as_ref(),
        &hex(vector.encapped),
        &hex(INFO),
        &hex(AAD),
        &hex(vector.content),
    );
    hex(vector.public) == with.public() && opened.is_ok_and(|opened| *opened == hex(PLAIN))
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
            "HPKE, base mode",
            "HPKE, auth mode",
        ];
        assert_eq!(check(), names.map(|name| (name, true)));
    }

    #[test]
    fn sealing_and_locking_work_with_real_randomness() {
        assert!(round_with_real_randomness());
    }
}
