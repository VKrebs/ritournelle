//! Rules shared by the server and the browser. No input or output here.

mod household;
mod id;
mod permission;
#[cfg(feature = "wasm")]
mod wasm;

pub use household::{Change, Household, Member, Profile, Rejected};
pub use id::{Id, NotAnId};
pub use permission::{Action, Person, Refusal, Role, may};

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
