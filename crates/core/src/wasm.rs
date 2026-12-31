//! What the browser can call: thin wrappers, with no logic of their own.
//!
//! What fails gives a short code (`keeper::Fault::code`). The texts and bytes of secrets
//! that come in are wiped here once they were used. Those that go out, and what the
//! browser itself holds, nobody can wipe.

use getrandom::SysRng;
use rand_core::UnwrapErr;
use wasm_bindgen::prelude::wasm_bindgen;
use zeroize::Zeroizing;

use crate::keeper::{self, Fault, MemberShown, Shown, UnreadShown};
use crate::record::Settings;

type Answer<T> = Result<T, &'static str>;

/// The randomness of the browser. Without it nothing goes on: the program stops.
fn random() -> UnwrapErr<SysRng> {
    UnwrapErr(SysRng)
}

#[wasm_bindgen]
pub fn check_code(code: &str) -> Vec<u8> {
    keeper::check_code(code)
}

#[wasm_bindgen]
pub fn ask_work(user_name: &str) -> Answer<Vec<u8>> {
    keeper::ask_work(user_name).map_err(Fault::code)
}

#[wasm_bindgen]
pub struct Founding(keeper::Founding);

#[wasm_bindgen]
impl Founding {
    #[wasm_bindgen(constructor)]
    pub fn new(
        household: String,
        time_zone: String,
        first_day: u8,
        name: &str,
        user_name: &str,
        password: String,
    ) -> Answer<Founding> {
        let password = Zeroizing::new(password);
        let settings = Settings {
            name: household,
            time_zone,
            first_day,
        };
        let made = keeper::Founding::new(settings, name, user_name, &password, &mut random());
        made.map(Self).map_err(Fault::code)
    }

    pub fn recovery_code(&self) -> String {
        self.0.recovery_code().to_string()
    }

    pub fn message(&self, code: &str, device: &str) -> Answer<Vec<u8>> {
        self.0.message(code, device).map_err(Fault::code)
    }

    pub fn sign_in(&self, device: &str) -> Answer<Vec<u8>> {
        self.0.sign_in(device).map_err(Fault::code)
    }

    pub fn kept(&self) -> Vec<u8> {
        self.0.kept().to_vec()
    }
}

#[wasm_bindgen]
pub struct Attempt(keeper::Attempt);

#[wasm_bindgen]
impl Attempt {
    #[wasm_bindgen(constructor)]
    pub fn new(user_name: &str, password: String, work: &[u8]) -> Answer<Attempt> {
        let password = Zeroizing::new(password);
        let made = keeper::Attempt::new(user_name, &password, work);
        made.map(Self).map_err(Fault::code)
    }

    pub fn message(&self, device: &str) -> Answer<Vec<u8>> {
        self.0.message(device).map_err(Fault::code)
    }

    pub fn unlock(&self, signed_in: &[u8]) -> Answer<Vec<u8>> {
        let kept = self.0.unlock(signed_in).map_err(Fault::code)?;
        Ok(kept.to_vec())
    }

    pub fn lock_again(&self, unlocked: Vec<u8>, kept: Vec<u8>) -> Answer<Option<Vec<u8>>> {
        let (unlocked, kept) = (Zeroizing::new(unlocked), Zeroizing::new(kept));
        let lock = self.0.lock_again(&unlocked, &kept, &mut random());
        lock.map_err(Fault::code)
    }
}

/// What was opened: what to show, and what to keep.
#[wasm_bindgen]
pub struct Opened {
    shown: Shown,
    kept: Zeroizing<Vec<u8>>,
}

/// Why nothing was opened, with what a person has to know of it.
#[wasm_bindgen]
pub struct Refusal(Fault);

#[wasm_bindgen]
impl Refusal {
    pub fn code(&self) -> String {
        self.0.code().to_owned()
    }

    pub fn offered(&self) -> Option<Vec<u8>> {
        self.0.offered()
    }

    pub fn missing(&self) -> u32 {
        self.0.missing()
    }
}

#[wasm_bindgen]
pub fn open(kept: Vec<u8>, everything: &[u8]) -> Result<Opened, Refusal> {
    let kept = Zeroizing::new(kept);
    let (shown, kept) = keeper::open(&kept, everything).map_err(Refusal)?;
    Ok(Opened { shown, kept })
}

#[wasm_bindgen]
pub fn open_new(
    unlocked: Vec<u8>,
    everything: &[u8],
    knew: Option<Vec<u8>>,
    accepted: &[u8],
) -> Result<Opened, Refusal> {
    let unlocked = Zeroizing::new(unlocked);
    let opened = keeper::open_new(&unlocked, everything, knew.as_deref(), accepted);
    let (shown, kept) = opened.map_err(Refusal)?;
    Ok(Opened { shown, kept })
}

#[wasm_bindgen]
pub fn known(kept: Vec<u8>) -> Answer<Vec<u8>> {
    keeper::known(&Zeroizing::new(kept)).map_err(Fault::code)
}

#[wasm_bindgen]
impl Opened {
    pub fn kept(&self) -> Vec<u8> {
        self.kept.to_vec()
    }

    pub fn name(&self) -> Option<String> {
        self.shown.settings.as_ref().map(|it| it.name.clone())
    }

    pub fn time_zone(&self) -> Option<String> {
        self.shown.settings.as_ref().map(|it| it.time_zone.clone())
    }

    pub fn first_day(&self) -> Option<u8> {
        self.shown.settings.as_ref().map(|it| it.first_day)
    }

    pub fn me(&self) -> String {
        self.shown.me.clone()
    }

    pub fn members(&self) -> Vec<Member> {
        self.shown.members.iter().cloned().map(Member).collect()
    }

    pub fn unread(&self) -> Vec<Unread> {
        self.shown.unread.iter().cloned().map(Unread).collect()
    }
}

#[wasm_bindgen]
pub struct Member(MemberShown);

#[wasm_bindgen]
impl Member {
    pub fn id(&self) -> String {
        self.0.id.clone()
    }

    pub fn name(&self) -> Option<String> {
        self.0.name.clone()
    }

    pub fn manager(&self) -> bool {
        self.0.manager
    }
}

#[wasm_bindgen]
pub struct Unread(UnreadShown);

#[wasm_bindgen]
impl Unread {
    pub fn of(&self) -> Option<String> {
        self.0.of.clone()
    }

    pub fn why(&self) -> String {
        self.0.why.to_owned()
    }

    pub fn by(&self) -> Option<String> {
        self.0.by.clone()
    }
}

/// The change that adds a member by name, which no page can make yet. The browser test of
/// the keeper needs a list of members that goes on.
#[cfg(feature = "vectors")]
#[wasm_bindgen]
pub fn add_a_member(kept: &[u8], everything: &[u8], name: &str) -> Option<Vec<u8>> {
    crate::vectors::add_a_member(kept, everything, name)
}

/// The published test values, one line each. For the browser test, never the app.
#[cfg(feature = "vectors")]
#[wasm_bindgen]
pub fn check_vectors() -> Vec<String> {
    let round = (
        "sealing, signing and locking with real randomness",
        crate::vectors::round_with_real_randomness(),
    );
    crate::vectors::check()
        .into_iter()
        .chain([round])
        .map(|(name, ok)| format!("{name}: {}", if ok { "ok" } else { "failed" }))
        .collect()
}

/// The work of one password, so that the browser test can time it.
#[cfg(feature = "vectors")]
#[wasm_bindgen]
pub fn stretch_as_for_a_password() -> bool {
    let stretched = crate::crypto::stretch(b"a password", &[0; 16], 65_536, 3);
    // Kept from the optimizer, which would else skip a result that nobody reads.
    std::hint::black_box(stretched).is_ok()
}

/// Keys made beforehand, so that the browser test times their use alone.
#[cfg(feature = "vectors")]
#[wasm_bindgen]
#[derive(Default)]
pub struct Timed(crate::vectors::Timed);

#[cfg(feature = "vectors")]
#[wasm_bindgen]
impl Timed {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Timed {
        Timed::default()
    }

    pub fn sign_and_verify(&self) -> bool {
        self.0.sign_and_verify()
    }

    pub fn lock_and_unlock(&self) -> bool {
        self.0.lock_and_unlock()
    }
}
