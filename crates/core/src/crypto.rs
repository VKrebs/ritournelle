//! Sealing, locking to a public key, signing and deriving. This is the only
//! module that names a cryptographic library: no cryptography is written here,
//! the libraries are only put together.
//!
//! What a quantum computer could break is doubled. Keys are locked with X25519
//! and ML-KEM-768 together (X-Wing), and signatures are Ed25519 and ML-DSA-65
//! together. Both of each have to be broken.
//!
//! Every use of a key has its own purpose, a text such as
//! `ritournelle/v1/record`, so that nothing made for one use works for another.

use std::fmt;

use argon2::{Algorithm, Argon2, AssociatedData, Block, ParamsBuilder, Version};
use chacha20poly1305::aead::{Aead, Payload};
use chacha20poly1305::{KeyInit, XChaCha20Poly1305};
use ed25519_dalek::{Signer, SigningKey, VerifyingKey};
use hkdf::Hkdf;
use hpke::aead::ChaCha20Poly1305;
use hpke::kdf::HkdfSha256;
use hpke::kem::XWing;
use hpke::{Deserializable, Kem, OpModeR, OpModeS, Serializable};
use ml_dsa::MlDsa65;
use rand_core::CryptoRng;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

/// The number that every stored form begins with. It is also part of what is
/// sealed and signed.
pub(crate) const FORMAT: u8 = 1;

/// The bytes of the random number that XChaCha20-Poly1305 uses once.
const NONCE: usize = 24;

// The uses that HKDF makes keys for. Each has its own label, so that the same
// purpose text gives another key for each: a secret that `derive` hands out,
// perhaps to the server, is never a key that seals or signs.
const DERIVE: &str = "derive";
const SEAL: &str = "seal";
const ED25519_KEY: &str = "ed25519-key";
const MLDSA_KEY: &str = "ml-dsa-65-key";
const RECEIVING_KEY: &str = "receiving-key";
const FROM_SHORT: &str = "from-16-bytes";

type Private = <XWing as Kem>::PrivateKey;
type PublicKey = <XWing as Kem>::PublicKey;
type Encapped = <XWing as Kem>::EncappedKey;
type MlDsaKey = ml_dsa::SigningKey<MlDsa65>;

// The sizes of the public keys, of a signature and of what X-Wing sends along.
const RECEIVING_PUBLIC: usize = 1216;
const ED25519_PUBLIC: usize = 32;
const MLDSA_PUBLIC: usize = 1952;
const ED25519_SIGNATURE: usize = 64;
const MLDSA_SIGNATURE: usize = 3309;
const ENCAPSULATED: usize = 1120;
// The bytes that show a change of what was sealed or locked.
const TAG: usize = 16;

/// What fails to open, or a signature that does not fit. It never says why.
#[derive(Debug, PartialEq, Eq)]
pub struct Unreadable;

/// A public key that nothing can be locked to, as it is not one.
#[derive(Debug, PartialEq, Eq)]
pub struct UnusableKey;

/// Work for a password that Argon2 refuses or this device has no memory for.
#[derive(Debug, PartialEq, Eq)]
pub struct UnusableWork;

/// Thirty-two secret bytes: wiped when dropped, never printed or compared.
/// The bytes stay in one place on the heap: moving the secret copies none.
pub struct Secret(Box<Zeroizing<[u8; 32]>>);

/// Bytes of one size that anyone may see. Boxed, as they are long.
macro_rules! public_bytes {
    ($(#[$doc:meta])* $name:ident, $length:expr) => {
        $(#[$doc])*
        #[derive(Clone, PartialEq, Eq)]
        pub struct $name(Box<[u8; $length]>);

        impl $name {
            pub fn as_bytes(&self) -> &[u8] {
                self.0.as_slice()
            }

            pub fn from_slice(bytes: &[u8]) -> Result<Self, Unreadable> {
                Box::<[u8; $length]>::try_from(Box::<[u8]>::from(bytes))
                    .map(Self)
                    .map_err(|_| Unreadable)
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_bytes(self.as_bytes())
            }
        }

        impl<'de> Deserialize<'de> for $name {
            /// Only this many bytes, as `from_slice` does.
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let bytes = <&[u8]>::deserialize(deserializer)?;
                Self::from_slice(bytes).map_err(|_| de::Error::custom("another size"))
            }
        }

        // The bytes would fill a screen, and tell a reader nothing.
        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(stringify!($name))
            }
        }
    };
}

public_bytes!(
    /// What others lock things to: ML-KEM-768, then X25519.
    ReceivingPublic,
    RECEIVING_PUBLIC
);
public_bytes!(
    /// What signatures are checked with: Ed25519, then ML-DSA-65.
    SigningPublic,
    ED25519_PUBLIC + MLDSA_PUBLIC
);
public_bytes!(
    /// Ed25519, then ML-DSA-65.
    Signature,
    ED25519_SIGNATURE + MLDSA_SIGNATURE
);

/// The key pair that others lock things to.
pub struct Receiving {
    // The private keys of the libraries, this one and those in `Signing`, wipe
    // themselves when dropped.
    private: Private,
    public: PublicKey,
}

/// The use of the fingerprint that names a signer in what they sign.
const SIGNER_PURPOSE: &str = "ritournelle/v1/signer";

/// The two key pairs that sign together.
pub struct Signing {
    classic: SigningKey,
    // Boxed, as it is many thousands of bytes.
    quantum: Box<MlDsaKey>,
    // Made once, as each signature names it.
    public: SigningPublic,
}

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
        let mut secret = Self::blank();
        rng.fill_bytes(secret.0.as_mut_slice());
        secret
    }

    /// The place of a secret, to fill where it is.
    fn blank() -> Self {
        Self(Box::new(Zeroizing::new([0; 32])))
    }

    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        let bytes = Zeroizing::new(bytes);
        let mut secret = Self::blank();
        secret.0.copy_from_slice(bytes.as_slice());
        secret
    }

    /// The bytes, to seal or lock a secret for those who may have it, or to send
    /// one that was derived for the server to see. Never to log, store as they
    /// are or compare.
    pub(crate) fn expose(&self) -> &[u8; 32] {
        &self.0
    }

    /// Reads a secret out of what was opened, straight into its wiped place.
    pub(crate) fn from_slice(bytes: &[u8]) -> Result<Self, Unreadable> {
        if bytes.len() != 32 {
            return Err(Unreadable);
        }
        let mut secret = Self::blank();
        secret.0.copy_from_slice(bytes);
        Ok(secret)
    }

    /// The secret that 16 secret bytes stand for, as in a recovery code, for
    /// this purpose.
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
    let mut key = Secret::blank();
    hkdf_sha256(None, input, &info, key.0.as_mut_slice())
        .expect("32 bytes are far under the most that HKDF gives");
    key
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

/// The length of what `seal` makes of so many bytes.
pub(crate) const fn sealed_length(content: usize) -> usize {
    1 + NONCE + content + TAG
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
    let cipher = XChaCha20Poly1305::new(key.expose().into());
    let payload = Payload {
        msg: ciphertext,
        aad: &bound(purpose, about),
    };
    cipher
        .decrypt(&(*nonce).into(), payload)
        .map(Zeroizing::new)
        .map_err(|_| Unreadable)
}

/// Locks content to a public key.
pub fn lock_to(
    to: &ReceivingPublic,
    purpose: &str,
    about: &[u8],
    content: &[u8],
    rng: &mut impl CryptoRng,
) -> Result<Vec<u8>, UnusableKey> {
    let to = to.read()?;
    let (encapped, ciphertext) =
        hpke::single_shot_seal_with_rng::<ChaCha20Poly1305, HkdfSha256, XWing>(
            &OpModeS::Base,
            &to,
            &bound(purpose, b""),
            content,
            &bound(purpose, about),
            rng,
        )
        .map_err(|_| UnusableKey)?;
    Ok([&[FORMAT][..], &encapped.to_bytes(), &ciphertext].concat())
}

/// The length of what `lock_to` makes of so many bytes.
pub(crate) const fn locked_length(content: usize) -> usize {
    1 + ENCAPSULATED + content + TAG
}

/// Opens what `lock_to` made.
///
/// It never says who locked it: anyone who knows the public key of `with`, the
/// server included, can have made the lock. The caller must check the content
/// in another way, such as against a signed fingerprint.
pub fn unlock(
    with: &Receiving,
    purpose: &str,
    about: &[u8],
    locked: &[u8],
) -> Result<Zeroizing<Vec<u8>>, Unreadable> {
    let [FORMAT, rest @ ..] = locked else {
        return Err(Unreadable);
    };
    let (encapped, ciphertext) = rest.split_first_chunk::<ENCAPSULATED>().ok_or(Unreadable)?;
    let (info, aad) = (bound(purpose, b""), bound(purpose, about));
    hpke_open(with, encapped, &info, &aad, ciphertext)
}

impl ReceivingPublic {
    /// Whether something can be locked to it.
    pub fn check_usable(&self) -> Result<(), UnusableKey> {
        self.read().map(|_| ())
    }

    fn read(&self) -> Result<PublicKey, UnusableKey> {
        PublicKey::from_bytes(self.as_bytes()).map_err(|_| UnusableKey)
    }
}

impl SigningPublic {
    /// Whether `verify` can ever take a signature for it.
    pub fn check_usable(&self) -> Result<(), UnusableKey> {
        let (classic, _any_bytes_are_a_key) = self.0.split_at(ED25519_PUBLIC);
        match VerifyingKey::try_from(classic) {
            Ok(classic) if !classic.is_weak() => Ok(()),
            _ => Err(UnusableKey),
        }
    }
}

impl Receiving {
    pub fn new(secret: &Secret) -> Self {
        Self::from_private(&secret.expand(RECEIVING_KEY, "").0)
    }

    pub(crate) fn from_private(private: &[u8; 32]) -> Self {
        let private = Private::from_bytes(private).expect("32 bytes are an X-Wing private key");
        let public = XWing::sk_to_pk(&private);
        Self { private, public }
    }

    pub fn public(&self) -> ReceivingPublic {
        ReceivingPublic(Box::new(self.public.to_bytes().into()))
    }
}

impl Signing {
    pub fn new(secret: &Secret) -> Self {
        let ed25519 = secret.expand(ED25519_KEY, "");
        let mldsa = secret.expand(MLDSA_KEY, "");
        Self::from_seeds(&ed25519.0, &mldsa.0)
    }

    pub fn public(&self) -> SigningPublic {
        self.public.clone()
    }

    /// The same content and purpose always give the same signature.
    pub fn sign(&self, purpose: &str, content: &[u8]) -> Signature {
        let message = signed(&self.public, purpose, content);
        let mut signature = Box::new([0; ED25519_SIGNATURE + MLDSA_SIGNATURE]);
        let (classic, quantum) = signature.split_at_mut(ED25519_SIGNATURE);
        classic.copy_from_slice(&self.sign_classic(&message));
        quantum.copy_from_slice(&self.sign_quantum(&message));
        Signature(signature)
    }
}

/// Whether the holder of `public` signed exactly this content for this purpose.
/// Both signatures must fit.
pub fn verify(
    public: &SigningPublic,
    purpose: &str,
    content: &[u8],
    signature: &Signature,
) -> Result<(), Unreadable> {
    let message = signed(public, purpose, content);
    let (public, public_quantum) = public.0.split_at(ED25519_PUBLIC);
    let (signature, signature_quantum) = signature.0.split_at(ED25519_SIGNATURE);
    verify_classic(public, &message, signature)?;
    verify_quantum(public_quantum, &message, signature_quantum)
}

/// The most memory that a password may take, 1 GiB. Far over what is asked of
/// any device, and under what would stop one.
const MOST_MEMORY_KIB: u32 = 1 << 20;

/// Turns a password into a secret with Argon2id, slowly on purpose.
///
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
    let mut stretched = Secret::blank();
    argon2id(&input, stretched.0.as_mut_slice()).ok_or(UnusableWork)?;
    Ok(stretched)
}

/// What both methods sign: the purpose, the whole public key of the signer by
/// its fingerprint, and the content. Without the key, one half of it could be
/// put beside another's, and a signature would serve both.
fn signed(public: &SigningPublic, purpose: &str, content: &[u8]) -> Zeroizing<Vec<u8>> {
    let signer = fingerprint(SIGNER_PURPOSE, public.as_bytes());
    bound(purpose, &[&signer[..], content].concat())
}

/// A SHA-256 digest that names this content for this purpose.
pub fn fingerprint(purpose: &str, content: &[u8]) -> [u8; 32] {
    Sha256::digest(bound(purpose, content).as_slice()).into()
}

/// Whether two fingerprints are the same. It takes as long wherever they differ, so
/// that nobody finds a right one piece by piece.
pub fn is_same(one: &[u8; 32], other: &[u8; 32]) -> bool {
    one.ct_eq(other).into()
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
    if input.memory_kib > MOST_MEMORY_KIB {
        return None;
    }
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
    encapped: &[u8],
    info: &[u8],
    aad: &[u8],
    content: &[u8],
) -> Result<Zeroizing<Vec<u8>>, Unreadable> {
    let encapped = Encapped::from_bytes(encapped).map_err(|_| Unreadable)?;
    hpke::single_shot_open::<ChaCha20Poly1305, HkdfSha256, XWing>(
        &OpModeR::Base,
        &with.private,
        &encapped,
        info,
        content,
        aad,
    )
    .map(Zeroizing::new)
    .map_err(|_| Unreadable)
}

impl Signing {
    pub(crate) fn from_seeds(ed25519: &[u8; 32], mldsa: &[u8; 32]) -> Self {
        let classic = SigningKey::from_bytes(ed25519);
        let quantum = Box::new(MlDsaKey::from_seed(mldsa.into()));
        let mut public = Box::new([0; ED25519_PUBLIC + MLDSA_PUBLIC]);
        let (first, rest) = public.split_at_mut(ED25519_PUBLIC);
        first.copy_from_slice(classic.verifying_key().as_bytes());
        let verifying: &ml_dsa::VerifyingKey<MlDsa65> = (*quantum).as_ref();
        rest.copy_from_slice(&verifying.encode());
        Self {
            classic,
            quantum,
            public: SigningPublic(public),
        }
    }

    pub(crate) fn sign_classic(&self, message: &[u8]) -> [u8; ED25519_SIGNATURE] {
        self.classic.sign(message).to_bytes()
    }

    pub(crate) fn sign_quantum(&self, message: &[u8]) -> Vec<u8> {
        // The deterministic form of FIPS 204, with an empty context: what the
        // signature is for is in the message already.
        self.quantum.sign(message).encode().to_vec()
    }
}

pub(crate) fn verify_classic(
    public: &[u8],
    message: &[u8],
    signature: &[u8],
) -> Result<(), Unreadable> {
    let public = VerifyingKey::try_from(public).map_err(|_| Unreadable)?;
    let signature = ed25519_dalek::Signature::from_slice(signature).map_err(|_| Unreadable)?;
    // The strict rule also refuses the weak keys and signatures that the plain
    // one lets through.
    public
        .verify_strict(message, &signature)
        .map_err(|_| Unreadable)
}

pub(crate) fn verify_quantum(
    public: &[u8],
    message: &[u8],
    signature: &[u8],
) -> Result<(), Unreadable> {
    let public = public.try_into().map_err(|_| Unreadable)?;
    let public = ml_dsa::VerifyingKey::<MlDsa65>::decode(public);
    let signature = ml_dsa::Signature::<MlDsa65>::try_from(signature).map_err(|_| Unreadable)?;
    if public.verify_with_context(message, &[], &signature) {
        Ok(())
    } else {
        Err(Unreadable)
    }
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
mod tests;
