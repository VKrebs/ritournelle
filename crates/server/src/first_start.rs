//! The first start of a server: nobody can sign in yet, and only whoever reads what the
//! server says, the person who runs it, can set it up.

use std::io::{self, Write};

use anyhow::{Result, anyhow};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use ritournelle_core::code::SetupCode;
use ritournelle_core::crypto::is_same;
use ritournelle_core::wire::{CheckCode, SetUp};

use crate::api::{Asked, Refused, Server, done, read};
use crate::random;
use crate::storage::Storage;
use crate::storage::households::Denied;

/// What the server keeps of the setup code: its fingerprint, in memory alone, until it
/// stops. Nothing if someone could sign in already when it started.
#[derive(Clone, Copy, Default)]
pub struct FirstStart(Option<[u8; 32]>);

impl FirstStart {
    /// Makes a code if nobody can sign in here yet. The caller says it.
    pub fn begin(storage: &Storage) -> Result<(Self, Option<SetupCode>)> {
        let known = storage.has_account();
        if known.map_err(|_| anyhow!("Could not read the data. Start the server again."))? {
            return Ok((Self(None), None));
        }
        let code = SetupCode::new(random::bytes()?);
        Ok((Self(Some(code.fingerprint())), Some(code)))
    }

    /// Whether this is the code, however it was typed. Tries are not counted: it has 80
    /// random bits, so nobody finds it by trying.
    fn knows(&self, typed: &str) -> bool {
        let typed = SetupCode::read(typed).map(|code| code.fingerprint());
        matches!((self.0, typed), (Some(code), Some(typed)) if is_same(&code, &typed))
    }
}

/// What the owner reads between the other lines of the log.
fn text(code: &SetupCode) -> String {
    format!(
        "This server is new. To set it up, open its address in a browser and enter this code:\n    \
         {code}\n\
         It works once. If the server starts again before that, it shows a new one instead.\n"
    )
}

/// Says the code to whoever runs the server, whatever is logged: without it, nobody
/// could begin. In one piece, so that no other line comes between.
pub fn say(code: &SetupCode) {
    // If standard error is closed, that is no reason to stop. If it is open and full, as
    // nobody takes what is in it, this waits, as every line of the log does.
    let _ = io::stderr().write_all(text(code).as_bytes());
}

/// Whether the code is right, so that nobody fills in the rest for nothing.
pub fn check_code(server: &Server, asked: &Asked) -> Result<Response, Refused> {
    let CheckCode { code } = read(asked)?;
    if server.storage.has_account()? {
        return Err(Denied::AlreadySetUp.into());
    }
    if !server.first_start.knows(&code) {
        return Err(Refused::WrongCode);
    }
    Ok(done())
}

/// Begins the household, and signs in who sent it. Without the code, nothing is told but
/// whether the server is new, which anyone can ask.
pub fn set_up(server: &Server, asked: &Asked) -> Result<Response, Refused> {
    let sent: SetUp = read(asked)?;
    if !server.first_start.knows(&sent.code) {
        let known = server.storage.has_account()?;
        return Err(if known {
            Denied::AlreadySetUp.into()
        } else {
            Refused::WrongCode
        });
    }
    // Sent again, it signs in like a password, so it counts like one: whoever knows the
    // code and the founding could try passwords here otherwise. Counted from the first
    // time on, so that none slips through while the household is being stored.
    let name = sent.user_name.as_str();
    server.attempts.begin(name, asked.now)?;
    let token = server.storage.set_up(&sent, asked.now)?;
    server.attempts.succeeded(name, asked.now);
    Ok(([(header::SET_COOKIE, token.cookie())], done()).into_response())
}

#[cfg(test)]
impl FirstStart {
    pub fn with(code: &str) -> Self {
        Self(Some(SetupCode::read(code).unwrap().fingerprint()))
    }
}

#[cfg(test)]
mod tests;
