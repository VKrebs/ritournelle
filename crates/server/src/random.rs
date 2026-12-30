//! The only place where the server makes something random.

use anyhow::{Context, Result};

/// So many bytes from the generator of the operating system. Without them the server
/// does nothing that needs them, and never takes others instead.
pub fn bytes<const LENGTH: usize>() -> Result<[u8; LENGTH]> {
    let mut bytes = [0; LENGTH];
    getrandom::fill(&mut bytes).context("This machine gives no random numbers.")?;
    Ok(bytes)
}
