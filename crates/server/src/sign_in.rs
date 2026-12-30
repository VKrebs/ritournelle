//! Signing in with a password, for people whom the server does not know yet.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use axum::http::header;
use axum::response::{IntoResponse, Response};
use ritournelle_core::unlock::UserName;
use ritournelle_core::wire::{AskWork, SignIn};
use unicode_normalization::UnicodeNormalization;

use crate::api::{Asked, Refused, Server, message, read};

/// How much work the password of a user takes. A name that nobody has gets the same
/// answer as others, each time the same.
pub fn work(server: &Server, asked: &Asked) -> Result<Response, Refused> {
    let AskWork { user_name } = read(asked)?;
    check_settled(&user_name)?;
    Ok(message(&server.storage.work_for(&user_name)?))
}

/// Opens a session for whoever knows the password. Whether nobody has the name or the
/// password is another shows in nothing: the limit comes first, and counts for each
/// name.
pub fn sign_in(server: &Server, asked: &Asked) -> Result<Response, Refused> {
    let sent: SignIn = read(asked)?;
    check_settled(&sent.user_name)?;
    let name = sent.user_name.as_str();
    let begun = server.attempts.begin(name, asked.now);
    begun.map_err(|Wait(seconds)| Refused::Wait(seconds))?;
    let (signed_in, token) = server.storage.sign_in(&sent, asked.now)?;
    server.attempts.succeeded(name, asked.now);
    let cookie = [(header::SET_COOKIE, token.cookie())];
    Ok((cookie, message(&signed_in)).into_response())
}

fn check_settled(user_name: &UserName) -> Result<(), Refused> {
    if is_settled(user_name) {
        Ok(())
    } else {
        Err(Refused::BadRequest)
    }
}

/// Whether a name is in its settled form (NFKC), in which characters that look and mean
/// the same are the same. The rest of its form is checked where it is read. Everything
/// that the server does with a user name comes after this question.
pub fn is_settled(user_name: &UserName) -> bool {
    let name = user_name.as_str();
    name.nfkc().eq(name.chars())
}

/// How many attempts with one name may fail in how many seconds, before the server
/// slows them down.
const FREE: usize = 10;
const WITHIN: i64 = 600;

/// The seconds between two attempts then.
const PAUSE: i64 = 30;

/// Of how many names the server remembers attempts.
const MOST_NAMES: usize = 10_000;

/// The attempts to sign in that failed, for each user name, whether someone has it or
/// not. Only in memory, and without where they came from.
#[derive(Default)]
pub struct Attempts(Mutex<HashMap<String, Vec<i64>>>);

/// So many seconds have to pass before the next attempt.
#[derive(Debug, PartialEq, Eq)]
pub struct Wait(pub i64);

impl Attempts {
    /// Counts an attempt as failed before anything is looked up, so that many at once
    /// are not free. One that has to wait does not count.
    pub fn begin(&self, user_name: &str, now: i64) -> Result<(), Wait> {
        let mut names = self.names();
        if !names.contains_key(user_name) && names.len() >= MOST_NAMES {
            forget_the_oldest(&mut names);
        }
        let times = names.entry(user_name.to_owned()).or_default();
        // None from the future either: the clock was wrong then.
        times.retain(|time| (now - WITHIN + 1..=now).contains(time));
        if let (true, Some(last)) = (times.len() >= FREE, times.last()) {
            let left = last + PAUSE - now;
            if left > 0 {
                return Err(Wait(left));
            }
        }
        times.push(now);
        Ok(())
    }

    /// Takes back what `begin` counted at that time, and nothing else: others may be
    /// guessing the password of someone who signs in often.
    pub fn succeeded(&self, user_name: &str, began: i64) {
        if let Some(times) = self.names().get_mut(user_name)
            && let Some(place) = times.iter().position(|time| *time == began)
        {
            times.remove(place);
        }
    }

    fn names(&self) -> MutexGuard<'_, HashMap<String, Vec<i64>>> {
        // Whatever a crash left there still counts.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The name whose last attempt is the longest ago. Whoever wants another name forgotten
/// has to try as many as there is room for.
fn forget_the_oldest(names: &mut HashMap<String, Vec<i64>>) {
    let oldest = names.iter().min_by_key(|(_, times)| times.last());
    if let Some(name) = oldest.map(|(name, _)| name.clone()) {
        names.remove(&name);
    }
}

#[cfg(test)]
mod tests;
