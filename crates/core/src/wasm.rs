//! What the browser can call: thin wrappers, with no logic of their own.

use wasm_bindgen::prelude::wasm_bindgen;

/// The version of the rules, as a JavaScript string.
#[wasm_bindgen]
pub fn version() -> String {
    crate::version().to_owned()
}
