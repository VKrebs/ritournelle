//! Rules shared by the server and the browser. No input or output here.

// A device believes no list of members whose signatures it did not check.
#[cfg(all(feature = "server", target_family = "wasm"))]
compile_error!("The feature `server` is not for browsers.");

pub mod approval;
pub mod code;
pub mod crypto;
pub mod device;
mod form;
mod household;
mod id;
pub mod keeper;
pub mod keys;
mod making;
mod names;
mod permission;
pub mod record;
pub mod roster;
pub mod unlock;
#[cfg(any(test, feature = "vectors"))]
mod vectors;
#[cfg(feature = "wasm")]
mod wasm;
pub mod wire;

pub use household::{Change, Household, Member, Present, Rejected};
pub use id::{Id, NotAnId};
pub use making::{NotMade, Wanted};
pub use permission::{Action, Person, Refusal, Role, may};
pub use record::{Profile, Settings};

/// The version of these rules, so that a program can tell which ones it runs.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_the_one_of_the_workspace() {
        assert_eq!(version(), "0.1.0-dev");
    }
}
