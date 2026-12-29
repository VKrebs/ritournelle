//! What the browser can call: thin wrappers, with no logic of their own.

use wasm_bindgen::prelude::wasm_bindgen;

/// The version of the rules, as a JavaScript string.
#[wasm_bindgen]
pub fn version() -> String {
    crate::version().to_owned()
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
