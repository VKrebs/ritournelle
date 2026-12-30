//! Who is signed in: a random token in a cookie, of which the server keeps a
//! fingerprint.

use std::fmt;

use anyhow::Result;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::Response;
use ritournelle_core::crypto::fingerprint;
use serde_json::json;

use crate::api::{Asked, Refused, Server};
use crate::storage::Storage;
use crate::storage::households::{Caller, Denied};
use crate::{random, web};

/// The name of the cookie. A browser takes one that begins with `__Host-` only over HTTPS
/// or from the same machine, and gives it to no other host. But a cookie knows no ports:
/// another program on the same host, whatever its port, gets this one too, and can put
/// its own in the place. So nothing else that is not trusted belongs on that host.
pub const COOKIE: &str = "__Host-ritournelle";

/// How many days a session lasts without being used, and so does its cookie.
pub const DAYS: i64 = 90;

/// Tells a fingerprint of a token from everything else that has one.
const PURPOSE: &str = "ritournelle/v1/session-token";

/// The day of a time, counted from 1970 in UTC. Of when a session was used, only that
/// is kept.
pub fn day(time: i64) -> i64 {
    time.div_euclid(24 * 3600)
}

/// The last day that no longer counts at this time: a session that was not used after it
/// has ended.
pub fn last_day_that_ended(now: i64) -> i64 {
    day(now) - DAYS
}

/// What shows that a request belongs to a session. Whoever has it is that member.
pub struct Token([u8; 32]);

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Token")
    }
}

impl Token {
    pub fn random() -> Result<Self> {
        random::bytes().map(Self)
    }

    /// The one that a request came with. No browser sends two cookies of our name, as they
    /// all have the same host and path. If there are two all the same, that is nobody.
    pub fn from_headers(headers: &HeaderMap) -> Option<Self> {
        let sent = headers.get_all(header::COOKIE).iter();
        let mut ours = sent
            // As bytes: other programs on this host have cookies of their own.
            .flat_map(|cookies| cookies.as_bytes().split(|byte| *byte == b';'))
            .filter_map(|cookie| {
                let rest = cookie.trim_ascii().strip_prefix(COOKIE.as_bytes())?;
                rest.strip_prefix(b"=")
            });
        let token = ours.next()?;
        ours.next().is_none().then(|| Self::read(token))?
    }

    /// Only as `cookie` writes it.
    fn read(text: &[u8]) -> Option<Self> {
        let digit = |character: u8| match character {
            b'0'..=b'9' => Some(character - b'0'),
            b'a'..=b'f' => Some(character - b'a' + 10),
            _ => None,
        };
        let mut bytes = [0; 32];
        if text.len() != 2 * bytes.len() {
            return None;
        }
        for (byte, pair) in bytes.iter_mut().zip(text.as_chunks::<2>().0) {
            *byte = digit(pair[0])? << 4 | digit(pair[1])?;
        }
        Some(Self(bytes))
    }

    /// What the server keeps of it. As the token is random, nobody finds it from that.
    pub fn fingerprint(&self) -> [u8; 32] {
        fingerprint(PURPOSE, &self.0)
    }

    /// What gives it to the browser, for as long as a session lasts without use.
    pub fn cookie(&self) -> HeaderValue {
        let token: String = self.0.iter().map(|byte| format!("{byte:02x}")).collect();
        set_cookie(&token, DAYS * 24 * 3600)
    }
}

#[cfg(test)]
impl Token {
    /// One that a test can make again.
    pub fn of_a_test(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }
}

/// Who sends a request with these headers. A cookie that cannot be read, or that belongs
/// to no session, is nobody.
pub fn identify(
    storage: &Storage,
    headers: &HeaderMap,
    now: i64,
) -> Result<Option<Caller>, Denied> {
    match Token::from_headers(headers) {
        Some(token) => storage.caller_of(&token, now),
        None => Ok(None),
    }
}

/// Whether this server is new, or whether who asks is signed in. Whoever cannot be told
/// that hears so: nobody is signed out by a database that fails.
pub fn state(server: &Server, asked: &Asked) -> Result<Response, Refused> {
    let caller = (server.identify)(&server.storage, &asked.headers, asked.now)?;
    let state = match caller {
        Some(_) => "signed_in",
        None if server.storage.has_account()? => "signed_out",
        None => "new",
    };
    let response = web::json(StatusCode::OK, json!({ "state": state }).to_string());
    Ok(match caller {
        Some(caller) => renew_cookie(response, &asked.headers, &caller),
        None => response,
    })
}

/// Sends the cookie again with the answer to the first use of a day, so that the browser
/// keeps it as long as the session lasts. Not if the session just ended.
pub fn renew_cookie(mut response: Response, headers: &HeaderMap, caller: &Caller) -> Response {
    let ended = response.status() == StatusCode::UNAUTHORIZED
        || response.headers().contains_key(header::SET_COOKIE);
    if caller.first_use_today
        && !ended
        && let Some(token) = Token::from_headers(headers)
    {
        let headers = response.headers_mut();
        headers.insert(header::SET_COOKIE, token.cookie());
    }
    response
}

/// Takes the cookie away from the browser.
pub fn no_cookie() -> HeaderValue {
    set_cookie("", 0)
}

/// No script reads it, it never crosses the network in the clear, and no request that
/// another site causes has it.
fn set_cookie(token: &str, seconds: i64) -> HeaderValue {
    let text =
        format!("{COOKIE}={token}; Max-Age={seconds}; Path=/; Secure; HttpOnly; SameSite=Strict");
    let mut value = HeaderValue::try_from(text).expect("it has plain characters only");
    value.set_sensitive(true);
    value
}

#[cfg(test)]
mod tests {
    use axum::http::header;

    use super::*;

    const HEX: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1eff";

    fn token() -> Token {
        let mut bytes = std::array::from_fn(|place| u8::try_from(place).unwrap());
        bytes[31] = 0xff;
        Token(bytes)
    }

    fn sent(cookies: &[&str]) -> Option<[u8; 32]> {
        let mut headers = HeaderMap::new();
        for cookie in cookies {
            let cookie = HeaderValue::from_bytes(cookie.as_bytes()).unwrap();
            headers.append(header::COOKIE, cookie);
        }
        Token::from_headers(&headers).map(|token| token.0)
    }

    #[test]
    fn the_cookie_is_hidden_from_scripts_and_bound_to_this_server() {
        let attributes = "Path=/; Secure; HttpOnly; SameSite=Strict";

        let cookie = token().cookie();
        assert_eq!(
            cookie,
            format!("__Host-ritournelle={HEX}; Max-Age=7776000; {attributes}")
        );
        // Whatever prints the headers of an answer leaves it out.
        assert_eq!(format!("{cookie:?}"), "Sensitive");
        assert_eq!(format!("{:?}", token()), "Token");

        // A browser forgets a cookie only for another with the same attributes.
        assert_eq!(
            no_cookie(),
            format!("__Host-ritournelle=; Max-Age=0; {attributes}")
        );
    }

    #[test]
    fn a_token_is_read_as_it_was_written() {
        let ours = format!("__Host-ritournelle={HEX}");

        for cookies in [
            &[&*ours][..],
            &[&format!("other=1; {ours}")],
            &[&format!("{ours};other=1")],
            &["a=b", &ours],
        ] {
            assert_eq!(sent(cookies), Some(token().0), "{cookies:?}");
        }
    }

    #[test]
    fn a_cookie_that_cannot_be_ours_is_nobody() {
        let with = |value: &str| format!("__Host-ritournelle={value}");
        let ours = with(HEX);

        for cookies in [
            &[][..],
            &[""],
            &["__Host-ritournelle"],
            &[&with("")],
            &[&with(&HEX[1..])],
            &[&with(&format!("{HEX}0"))],
            &[&with(&HEX.to_uppercase())],
            &[&with(&format!("+{}", &HEX[1..]))],
            &[&with(&format!("g{}", &HEX[1..]))],
            &[&with(&format!("\"{HEX}\""))],
            &[&with(&format!("é{}", &HEX[2..]))],
            &[&format!("ritournelle={HEX}")],
            &[&format!("__host-ritournelle={HEX}")],
            // Two of our name: one of them is not from here.
            &[&format!("{ours}; {ours}")],
            &[&ours, &ours],
            &[&format!("{ours}; __Host-ritournelle=x")],
        ] {
            assert_eq!(sent(cookies), None, "{cookies:?}");
        }
    }

    #[test]
    fn a_day_begins_at_midnight() {
        let days = [-1, 0, 86_399, 86_400, 172_799].map(day);

        assert_eq!(days, [-1, 0, 0, 1, 1]);
    }
}
