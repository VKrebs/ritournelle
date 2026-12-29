//! Sealing, locking to a public key, signing and deriving. This is the only
//! module that names a cryptographic library: no cryptography is written here,
//! the libraries are only put together.
//!
//! Every use of a key has its own purpose, a text such as
//! `ritournelle/v1/record`, so that nothing made for one use works for another.

use std::fmt;

use argon2::{Algorithm, Argon2, AssociatedData, Block, ParamsBuilder, Version};
use chacha20poly1305::aead::{Aead, Payload};
use chacha20poly1305::{KeyInit, XChaCha20Poly1305};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use hkdf::Hkdf;
use hpke::aead::ChaCha20Poly1305;
use hpke::kdf::HkdfSha256;
use hpke::kem::X25519HkdfSha256;
use hpke::{Deserializable, Kem, OpModeR, OpModeS, Serializable};
use rand_core::CryptoRng;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

/// The number that every stored form begins with. It is also part of what is
/// sealed and signed.
const FORMAT: u8 = 1;

/// The bytes of the random number that XChaCha20-Poly1305 uses once.
const NONCE: usize = 24;

// The uses that HKDF makes keys for. Each has its own label, so that the same
// purpose text gives another key for each: a secret that `derive` hands out,
// perhaps to the server, is never a key that seals or signs.
const DERIVE: &str = "derive";
const SEAL: &str = "seal";
const SIGNING_KEY: &str = "signing-key";
const RECEIVING_KEY: &str = "receiving-key";
const FROM_SHORT: &str = "from-16-bytes";

type Private = <X25519HkdfSha256 as Kem>::PrivateKey;
type PublicKey = <X25519HkdfSha256 as Kem>::PublicKey;
type Encapped = <X25519HkdfSha256 as Kem>::EncappedKey;

/// What fails to open, or a signature that does not fit. It never says why.
#[derive(Debug, PartialEq, Eq)]
pub struct Unreadable;

/// A public key that nothing can be locked to: anyone could open the lock.
#[derive(Debug, PartialEq, Eq)]
pub struct UnusableKey;

/// Work for a password that Argon2 refuses or this device has no memory for.
#[derive(Debug, PartialEq, Eq)]
pub struct UnusableWork;

/// Thirty-two secret bytes: wiped when dropped, never printed or compared.
pub struct Secret(Zeroizing<[u8; 32]>);

/// The key pair that others lock things to.
pub struct Receiving {
    // Both libraries' private keys, this one and the one in `Signing`, wipe
    // themselves when dropped.
    private: Private,
    public: PublicKey,
}

/// The key pair that signs.
pub struct Signing(SigningKey);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret")
    }
}

impl fmt::Debug for Receiving {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Receiving")
    }
}

impl fmt::Debug for Signing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Signing")
    }
}

impl Secret {
    pub fn random(rng: &mut impl CryptoRng) -> Self {
        let mut bytes = Zeroizing::new([0; 32]);
        rng.fill_bytes(bytes.as_mut_slice());
        Self(bytes)
    }

    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(Zeroizing::new(bytes))
    }

    /// The bytes, to seal or lock a secret for those who may have it, or to send
    /// one that was derived for the server to see. Never to log, store as they
    /// are or compare.
    #[cfg_attr(not(test), expect(dead_code, reason = "for the modules of the keys"))]
    pub(crate) fn expose(&self) -> &[u8; 32] {
        &self.0
    }

    /// Reads a secret out of what was opened, straight into its wiped place.
    #[cfg_attr(not(test), expect(dead_code, reason = "for the modules of the keys"))]
    pub(crate) fn from_slice(bytes: &[u8]) -> Result<Self, Unreadable> {
        if bytes.len() != 32 {
            return Err(Unreadable);
        }
        let mut secret = Zeroizing::new([0; 32]);
        secret.copy_from_slice(bytes);
        Ok(Self(secret))
    }

    /// The secret that 16 secret bytes stand for, as in a link or a recovery
    /// code, for this purpose.
    pub fn from_short(short: &[u8; 16], purpose: &str) -> Self {
        expand(short, FROM_SHORT, purpose)
    }

    /// Another secret for this purpose, from which this one cannot be found.
    pub fn derive(&self, purpose: &str) -> Secret {
        self.expand(DERIVE, purpose)
    }

    fn expand(&self, label: &str, purpose: &str) -> Secret {
        expand(self.0.as_slice(), label, purpose)
    }
}

/// HKDF-SHA-256 for one use of a key: the label and the purpose are framed by
/// `bound`, so that they cannot run into each other.
fn expand(input: &[u8], label: &str, purpose: &str) -> Secret {
    let info = bound(label, purpose.as_bytes());
    let mut key = Zeroizing::new([0; 32]);
    hkdf_sha256(None, input, &info, key.as_mut_slice())
        .expect("32 bytes are far under the most that HKDF gives");
    Secret(key)
}

/// Seals content so that only the same key, purpose and `about` open it.
/// `about` says what the content belongs to, and is not part of the result.
pub fn seal(
    key: &Secret,
    purpose: &str,
    about: &[u8],
    content: &[u8],
    rng: &mut impl CryptoRng,
) -> Vec<u8> {
    let mut nonce = [0; NONCE];
    rng.fill_bytes(&mut nonce);
    let key = key.expand(SEAL, purpose);
    let ciphertext = xchacha_seal(&key.0, &nonce, &bound(purpose, about), content);
    [&[FORMAT][..], &nonce, &ciphertext].concat()
}

pub fn open(
    key: &Secret,
    purpose: &str,
    about: &[u8],
    sealed: &[u8],
) -> Result<Zeroizing<Vec<u8>>, Unreadable> {
    let [FORMAT, rest @ ..] = sealed else {
        return Err(Unreadable);
    };
    let (nonce, ciphertext) = rest.split_first_chunk::<NONCE>().ok_or(Unreadable)?;
    // Borrowed, so that no copy of the key is left behind.
    let key = key.expand(SEAL, purpose);
    let cipher = XChaCha20Poly1305::new((&*key.0).into());
    let payload = Payload {
        msg: ciphertext,
        aad: &bound(purpose, about),
    };
    cipher
        .decrypt(&(*nonce).into(), payload)
        .map(Zeroizing::new)
        .map_err(|_| Unreadable)
}

/// Locks content to a public key. With `from`, the receiver can also tell that
/// it was locked by the holder of that key pair.
pub fn lock_to(
    to: &[u8; 32],
    from: Option<&Receiving>,
    purpose: &str,
    about: &[u8],
    content: &[u8],
    rng: &mut impl CryptoRng,
) -> Result<Vec<u8>, UnusableKey> {
    let to = PublicKey::from_bytes(to).map_err(|_| UnusableKey)?;
    let mode = match from {
        None => OpModeS::Base,
        Some(from) => OpModeS::Auth((from.private.clone(), from.public.clone())),
    };
    // Fails for a key with which the shared secret is all zeros.
    let (encapped, ciphertext) =
        hpke::single_shot_seal_with_rng::<ChaCha20Poly1305, HkdfSha256, X25519HkdfSha256>(
            &mode,
            &to,
            &bound(purpose, b""),
            content,
            &bound(purpose, about),
            rng,
        )
        .map_err(|_| UnusableKey)?;
    Ok([&[FORMAT][..], &encapped.to_bytes(), &ciphertext].concat())
}

/// Opens what `lock_to` made. `from` is the public key of the expected sender,
/// or `None` for content locked without one.
///
/// With `None`, anyone who knows the public key of `with`, the server included,
/// can have made the lock. The caller must then check the content in another
/// way, such as against a signed fingerprint.
pub fn unlock(
    with: &Receiving,
    from: Option<&[u8; 32]>,
    purpose: &str,
    about: &[u8],
    locked: &[u8],
) -> Result<Zeroizing<Vec<u8>>, Unreadable> {
    let [FORMAT, rest @ ..] = locked else {
        return Err(Unreadable);
    };
    let (encapped, ciphertext) = rest.split_first_chunk::<32>().ok_or(Unreadable)?;
    let (info, aad) = (bound(purpose, b""), bound(purpose, about));
    hpke_open(with, from, encapped, &info, &aad, ciphertext)
}

impl Receiving {
    pub fn new(secret: &Secret) -> Self {
        let seed = secret.expand(RECEIVING_KEY, "");
        let (private, public) = X25519HkdfSha256::derive_keypair(seed.0.as_slice());
        Self { private, public }
    }

    pub fn public(&self) -> [u8; 32] {
        self.public.to_bytes().into()
    }
}

impl Signing {
    pub fn new(secret: &Secret) -> Self {
        Self::from_seed(&secret.expand(SIGNING_KEY, "").0)
    }

    pub fn public(&self) -> [u8; 32] {
        self.0.verifying_key().to_bytes()
    }

    pub fn sign(&self, purpose: &str, content: &[u8]) -> [u8; 64] {
        self.sign_message(&bound(purpose, content))
    }
}

/// Whether the holder of `public` signed exactly this content for this purpose.
pub fn verify(
    public: &[u8; 32],
    purpose: &str,
    content: &[u8],
    signature: &[u8; 64],
) -> Result<(), Unreadable> {
    verify_message(public, &bound(purpose, content), signature)
}

/// Turns a password into a secret with Argon2id, slowly on purpose.
/// The work may come from a server: what cannot be done is refused. How little
/// and how much is acceptable is for the caller to decide.
pub fn stretch(
    password: &[u8],
    salt: &[u8; 16],
    memory_kib: u32,
    passes: u32,
) -> Result<Secret, UnusableWork> {
    let input = Argon2idInput {
        password,
        salt,
        secret: &[],
        data: &[],
        memory_kib,
        passes,
        lanes: 1,
    };
    let mut stretched = Zeroizing::new([0; 32]);
    argon2id(&input, stretched.as_mut_slice()).ok_or(UnusableWork)?;
    Ok(Secret(stretched))
}

/// A SHA-256 digest that names this content for this purpose.
pub fn fingerprint(purpose: &str, content: &[u8]) -> [u8; 32] {
    Sha256::digest(bound(purpose, content).as_slice()).into()
}

/// What is sealed or signed besides the content itself: the format, the purpose
/// with its length, so that it cannot run into what follows, then the rest.
fn bound(purpose: &str, rest: &[u8]) -> Zeroizing<Vec<u8>> {
    let length = (purpose.len() as u64).to_be_bytes();
    Zeroizing::new([&[FORMAT][..], &length, purpose.as_bytes(), rest].concat())
}

// The libraries with the settings used here, on raw keys and without a purpose.
// The functions above are made of these, and `vectors` checks them against
// published values. Nothing else may use them.

pub(crate) fn xchacha_seal(
    key: &[u8; 32],
    nonce: &[u8; 24],
    aad: &[u8],
    content: &[u8],
) -> Vec<u8> {
    let payload = Payload { msg: content, aad };
    XChaCha20Poly1305::new(key.into())
        .encrypt(&(*nonce).into(), payload)
        .expect("the content is far under the most that the cipher takes")
}

pub(crate) struct Argon2idInput<'a> {
    pub password: &'a [u8],
    pub salt: &'a [u8],
    pub secret: &'a [u8],
    pub data: &'a [u8],
    pub memory_kib: u32,
    pub passes: u32,
    pub lanes: u32,
}

pub(crate) fn argon2id(input: &Argon2idInput<'_>, out: &mut [u8]) -> Option<()> {
    let data = AssociatedData::new(input.data).ok()?;
    let params = ParamsBuilder::new()
        .m_cost(input.memory_kib)
        .t_cost(input.passes)
        .p_cost(input.lanes)
        .output_len(out.len())
        .data(data)
        .build()
        .ok()?;
    // Held here rather than inside the library, so that it is wiped, and asked
    // for in a way that says no instead of stopping the program.
    let mut memory = Zeroizing::new(Vec::new());
    memory.try_reserve_exact(params.block_count()).ok()?;
    memory.resize(params.block_count(), Block::default());
    let argon = Argon2::new_with_secret(input.secret, Algorithm::Argon2id, Version::V0x13, params);
    argon
        .ok()?
        .hash_password_into_with_memory(input.password, input.salt, out, memory.as_mut_slice())
        .ok()
}

pub(crate) fn hkdf_sha256(
    salt: Option<&[u8]>,
    ikm: &[u8],
    info: &[u8],
    out: &mut [u8],
) -> Option<()> {
    Hkdf::<Sha256>::new(salt, ikm).expand(info, out).ok()
}

pub(crate) fn hpke_open(
    with: &Receiving,
    from: Option<&[u8; 32]>,
    encapped: &[u8],
    info: &[u8],
    aad: &[u8],
    content: &[u8],
) -> Result<Zeroizing<Vec<u8>>, Unreadable> {
    let mode = match from {
        None => OpModeR::Base,
        Some(from) => OpModeR::Auth(PublicKey::from_bytes(from).map_err(|_| Unreadable)?),
    };
    let encapped = Encapped::from_bytes(encapped).map_err(|_| Unreadable)?;
    hpke::single_shot_open::<ChaCha20Poly1305, HkdfSha256, X25519HkdfSha256>(
        &mode,
        &with.private,
        &encapped,
        info,
        content,
        aad,
    )
    .map(Zeroizing::new)
    .map_err(|_| Unreadable)
}

#[cfg(any(test, feature = "vectors"))]
impl Receiving {
    pub(crate) fn from_private(private: &[u8; 32]) -> Option<Self> {
        let private = Private::from_bytes(private).ok()?;
        let public = X25519HkdfSha256::sk_to_pk(&private);
        Some(Self { private, public })
    }
}

impl Signing {
    pub(crate) fn from_seed(seed: &[u8; 32]) -> Self {
        Self(SigningKey::from_bytes(seed))
    }

    pub(crate) fn sign_message(&self, message: &[u8]) -> [u8; 64] {
        self.0.sign(message).to_bytes()
    }
}

pub(crate) fn verify_message(
    public: &[u8; 32],
    message: &[u8],
    signature: &[u8; 64],
) -> Result<(), Unreadable> {
    let public = VerifyingKey::from_bytes(public).map_err(|_| Unreadable)?;
    // The strict rule also refuses the weak keys and signatures that the plain
    // one lets through.
    public
        .verify_strict(message, &Signature::from_bytes(signature))
        .map_err(|_| Unreadable)
}

/// Randomness that is the same at every run, so that tests can hold exact bytes.
/// Compiled for tests only: nothing else may ever use it.
#[cfg(test)]
pub(crate) mod test_random {
    use std::convert::Infallible;

    use rand_core::{TryCryptoRng, TryRng};
    use sha2::{Digest, Sha256};

    #[derive(Default)]
    pub(crate) struct NotRandom(u64);

    impl TryRng for NotRandom {
        type Error = Infallible;

        fn try_next_u32(&mut self) -> Result<u32, Infallible> {
            let mut bytes = [0; 4];
            self.try_fill_bytes(&mut bytes)?;
            Ok(u32::from_le_bytes(bytes))
        }

        fn try_next_u64(&mut self) -> Result<u64, Infallible> {
            let mut bytes = [0; 8];
            self.try_fill_bytes(&mut bytes)?;
            Ok(u64::from_le_bytes(bytes))
        }

        fn try_fill_bytes(&mut self, bytes: &mut [u8]) -> Result<(), Infallible> {
            for part in bytes.chunks_mut(32) {
                let block = Sha256::digest(self.0.to_le_bytes());
                part.copy_from_slice(&block[..part.len()]);
                self.0 += 1;
            }
            Ok(())
        }
    }

    impl TryCryptoRng for NotRandom {}
}

#[cfg(test)]
mod tests {
    use super::test_random::NotRandom;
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

    fn locked(from: Option<&Receiving>, content: &[u8]) -> Vec<u8> {
        let to = receiving(2).public();
        lock_to(
            &to,
            from,
            PURPOSE,
            ABOUT,
            content,
            &mut NotRandom::default(),
        )
        .unwrap()
    }

    /// Each byte in turn, with its lowest and then its highest bit changed.
    fn changed(bytes: &[u8]) -> impl Iterator<Item = Vec<u8>> {
        (0..bytes.len()).flat_map(move |place| {
            [0x01, 0x80].map(|bit| {
                let mut other = bytes.to_vec();
                other[place] ^= bit;
                other
            })
        })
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
        let sender = receiving(3);
        for from in [None, Some(&sender)] {
            let locked = locked(from, CONTENT);
            let public = from.map(Receiving::public);
            let unlock_with = |with, purpose, about| {
                unlock(&receiving(with), public.as_ref(), purpose, about, &locked)
            };

            assert_eq!(unlock_with(2, PURPOSE, ABOUT).unwrap().as_slice(), CONTENT);
            assert_eq!(unlock_with(4, PURPOSE, ABOUT), Err(Unreadable));
            assert_eq!(unlock_with(2, OTHER_PURPOSE, ABOUT), Err(Unreadable));
            assert_eq!(unlock_with(2, PURPOSE, b"household 2"), Err(Unreadable));
        }
    }

    #[test]
    fn a_change_of_any_byte_is_noticed() {
        let key = secret(1);
        for other in changed(&sealed(CONTENT)) {
            assert_eq!(open(&key, PURPOSE, ABOUT, &other), Err(Unreadable));
        }

        let with = receiving(2);
        let sender = receiving(3);
        for from in [None, Some(&sender)] {
            let public = from.map(Receiving::public);
            for other in changed(&locked(from, CONTENT)) {
                let opened = unlock(&with, public.as_ref(), PURPOSE, ABOUT, &other);
                assert_eq!(opened, Err(Unreadable));
            }
        }

        let public = signing(1).public();
        let signature = signing(1).sign(PURPOSE, CONTENT);
        assert_eq!(verify(&public, PURPOSE, CONTENT, &signature), Ok(()));
        for other in changed(CONTENT) {
            assert_eq!(
                verify(&public, PURPOSE, &other, &signature),
                Err(Unreadable)
            );
        }
        for other in changed(&signature) {
            let other = other.try_into().unwrap();
            assert_eq!(verify(&public, PURPOSE, CONTENT, &other), Err(Unreadable));
        }
        for other in changed(&public) {
            let other = other.try_into().unwrap();
            assert_eq!(
                verify(&other, PURPOSE, CONTENT, &signature),
                Err(Unreadable)
            );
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
        let first = lock_to(&to, None, PURPOSE, ABOUT, CONTENT, &mut rng).unwrap();
        let second = lock_to(&to, None, PURPOSE, ABOUT, CONTENT, &mut rng).unwrap();
        assert_ne!(first, second);

        assert_ne!(*Secret::random(&mut rng).0, *Secret::random(&mut rng).0);
    }

    #[test]
    fn a_lock_from_someone_else_does_not_open() {
        let with = receiving(2);
        let expected = receiving(3).public();

        for locked in [locked(Some(&receiving(4)), CONTENT), locked(None, CONTENT)] {
            let opened = unlock(&with, Some(&expected), PURPOSE, ABOUT, &locked);
            assert_eq!(opened, Err(Unreadable));
        }
        // And one with a sender does not pass for one without.
        let signed = locked(Some(&receiving(3)), CONTENT);
        assert_eq!(
            unlock(&with, None, PURPOSE, ABOUT, &signed),
            Err(Unreadable)
        );
    }

    /// Public keys of small order: every private key shares all zeros with them.
    fn weak_keys() -> [[u8; 32]; 2] {
        let mut one = [0; 32];
        one[0] = 1;
        [[0; 32], one]
    }

    #[test]
    fn nothing_is_locked_to_a_key_that_shares_only_zeros() {
        let sender = receiving(3);
        for to in weak_keys() {
            for from in [None, Some(&sender)] {
                let mut rng = NotRandom::default();
                let locked = lock_to(&to, from, PURPOSE, ABOUT, CONTENT, &mut rng);
                assert_eq!(locked, Err(UnusableKey));
            }
        }
    }

    #[test]
    fn a_sender_key_that_shares_only_zeros_opens_nothing() {
        let locked = locked(Some(&receiving(3)), CONTENT);
        for from in weak_keys() {
            let opened = unlock(&receiving(2), Some(&from), PURPOSE, ABOUT, &locked);
            assert_eq!(opened, Err(Unreadable));
        }
    }

    #[test]
    fn anything_too_short_is_unreadable() {
        let key = secret(1);
        let with = receiving(2);
        // Format, random number and tag; format, public key and tag.
        let sealed = sealed(b"");
        let locked = locked(None, b"");
        assert_eq!((sealed.len(), locked.len()), (1 + 24 + 16, 1 + 32 + 16));
        assert!(open(&key, PURPOSE, ABOUT, &sealed).unwrap().is_empty());
        assert!(
            unlock(&with, None, PURPOSE, ABOUT, &locked)
                .unwrap()
                .is_empty()
        );

        for length in 0..sealed.len() {
            for short in [&sealed[..length], &vec![FORMAT; length]] {
                assert_eq!(open(&key, PURPOSE, ABOUT, short), Err(Unreadable));
            }
        }
        for length in 0..locked.len() {
            for short in [&locked[..length], &vec![FORMAT; length]] {
                let opened = unlock(&with, None, PURPOSE, ABOUT, short);
                assert_eq!(opened, Err(Unreadable));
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
        // A public key of small order, with a signature that the lenient rule
        // accepts whatever was signed.
        let public = weak_keys()[1];
        let mut signature = [0; 64];
        signature[0] = 1;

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
    fn each_purpose_gets_its_own_key() {
        let secret = secret(1);
        let derived = secret.derive(PURPOSE);
        assert_eq!(*derived.0, *secret.derive(PURPOSE).0);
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

            let signing = Signing::from_seed(&derived.0).public();
            assert_ne!(Signing::new(&secret).public(), signing, "signing, {text:?}");
            let receiving = Receiving::new(&derived).public();
            assert_ne!(Receiving::new(&secret).public(), receiving, "{text:?}");
        }
    }

    #[test]
    fn labels_and_purposes_cannot_run_into_each_other() {
        let secret = secret(1);
        assert_ne!(*secret.expand("ab", "c").0, *secret.expand("a", "bc").0);
        let uses = [DERIVE, SEAL, SIGNING_KEY, RECEIVING_KEY, FROM_SHORT];
        for (place, label) in uses.iter().enumerate() {
            for other in &uses[place + 1..] {
                let (one, two) = (secret.expand(label, PURPOSE), secret.expand(other, PURPOSE));
                assert_ne!(*one.0, *two.0, "{label} and {other}");
            }
        }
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
        // No memory and no pass, too little memory, no pass, and four terabytes.
        for (memory, passes) in [(0, 0), (7, 1), (8, 0), (u32::MAX, 1)] {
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
    }

    #[test]
    fn stored_forms_still_open() {
        // Bytes of format 1, made with fixed randomness. A change that no longer
        // reads them would lose what households stored.
        let sealed = unhex(STORED_SEALED);
        let locked_base = unhex(STORED_LOCKED);
        let locked_auth = unhex(STORED_LOCKED_FROM);
        let with = receiving(2);
        let from = receiving(3).public();
        for bytes in [&sealed, &locked_base, &locked_auth] {
            assert_eq!(bytes[0], 1);
        }

        let opened = open(&secret(1), PURPOSE, ABOUT, &sealed).unwrap();
        assert_eq!(opened.as_slice(), CONTENT);
        let opened = unlock(&with, None, PURPOSE, ABOUT, &locked_base).unwrap();
        assert_eq!(opened.as_slice(), CONTENT);
        let opened = unlock(&with, Some(&from), PURPOSE, ABOUT, &locked_auth).unwrap();
        assert_eq!(opened.as_slice(), CONTENT);

        // What is made again from the same secret must be what was stored.
        assert_eq!(hex(&signing(1).public()), STORED_SIGNING_PUBLIC);
        assert_eq!(hex(&with.public()), STORED_RECEIVING_PUBLIC);
        assert_eq!(hex(&signing(1).sign(PURPOSE, CONTENT)), STORED_SIGNATURE);
        assert_eq!(hex(&*secret(1).derive(PURPOSE).0), STORED_DERIVED);
        assert_eq!(hex(&fingerprint(PURPOSE, CONTENT)), STORED_FINGERPRINT);
        let stretched = stretch(b"password", &[1; 16], SMALL.0, SMALL.1).unwrap();
        assert_eq!(hex(&*stretched.0), STORED_STRETCHED);
        let short = Secret::from_short(&[1; 16], PURPOSE);
        assert_eq!(hex(&*short.0), STORED_FROM_SHORT);
    }

    const STORED_FROM_SHORT: &str =
        "17ae8898aebc4d08092849dbcafb536a9bd1b30d64f50009e5cc599139d5db5d";
    const STORED_SEALED: &str = "01af5570f5a1810b7af78caf4bc70a660f0df51e42baf91d4d29c65cebaa6fe5f0bbad41836e56cbeea60084caf7da802527db68caa8512b5d";
    const STORED_LOCKED: &str = "01f0e4773fc0597b1c11e5839f2e0162474efc3cd126b45b241a676d6fada1867dc3d94522a2337847765d73af310b64ada40769a728ee2e4bb1db484c75c18491";
    const STORED_LOCKED_FROM: &str = "01f0e4773fc0597b1c11e5839f2e0162474efc3cd126b45b241a676d6fada1867d704b0403bf46c08ebc2bb07bc52b0143301a10894edfb1b628c4bb9a0ec8dd59";
    const STORED_SIGNING_PUBLIC: &str =
        "c7da21fe2341f68cbedf559c9a8cfbc3b4ea59df5ea0dd9a8b61c5f482e9ce79";
    const STORED_RECEIVING_PUBLIC: &str =
        "cdfc38240135589ede1d068801a4ec279a0961074cfe9fa0bb9922acba29a76d";
    const STORED_SIGNATURE: &str = "c124fb480bc03d0a461593196e908d016d3abd6c9759b00290e1ca54ec85376c5f2741b6e4ef70a25cbcc4f45e145156c9aacfd4c0356a02de267e266024740e";
    const STORED_DERIVED: &str = "20f00c4913606d4b565dd494876dd282ee0c43939d061ca05d078d13ea9cd679";
    const STORED_FINGERPRINT: &str =
        "68c254d3025099bce4d6a7af48012d1d0c37e2b5483be5e6ab063b44f03c564b";
    const STORED_STRETCHED: &str =
        "55dbcec536a7ea872cbe528dfbbdb777efd2d13a7c8ea45133d0f58684ca1fe7";
}
