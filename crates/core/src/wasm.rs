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
        "sealing and locking with real randomness",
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
    // Kept from the optimizer, which would else skip a result that nobody reads.
    let stretched = crate::crypto::stretch(b"a password", &[0; 16], 65_536, 3);
    std::hint::black_box(stretched).is_ok()
}
