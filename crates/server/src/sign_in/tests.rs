//! The tests of `sign_in`, and of sessions over HTTP.

use std::convert::Infallible;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::task::{Context, Poll};

use axum::body::{Body, Bytes, HttpBody};
use axum::http::{Method, StatusCode};
use http_body::Frame;
use ritournelle_core::device::{Kept, Seen};
use ritournelle_core::unlock::{Means, Work, from_password, unlock};
use ritournelle_core::wire::{AskWork, Everything, Message, SignIn, SignedIn};
use tempfile::TempDir;
use tokio::runtime::Builder;

use super::*;
use crate::api::tests::{
    Answer, PASSWORD_LOCK, SESSION, Server, WORK, ask, assert_done, assert_refused, filled, look,
    method_of, new_lock, only_a, request, send, serve, serve_at, stopped,
};
use crate::api::{ADDRESSES, OPEN_ADDRESSES};
use crate::devices::{
    self, DRAFT, KIM, PASSWORD, SAM, SETUP_CODE, ada, cookie_of, device_of, id, mended, sam,
    sign_in_as,
};
use crate::sessions;
use crate::storage::households::Caller;
use crate::storage::{Clock, Storage};

const NOON: i64 = 1_800_000_000;

#[test]
fn ten_attempts_are_free_and_then_one_every_thirty_seconds() {
    let attempts = Attempts::default();
    for second in 0..10 {
        assert_eq!(attempts.begin("sam", NOON + second), Ok(()));
    }

    // From the last one on. One that has to wait is none.
    assert_eq!(attempts.begin("sam", NOON + 9), Err(Wait(30)));
    assert_eq!(attempts.begin("sam", NOON + 38), Err(Wait(1)));
    assert_eq!(attempts.begin("sam", NOON + 39), Ok(()));
    assert_eq!(attempts.begin("sam", NOON + 39), Err(Wait(30)));
    assert_eq!(attempts.begin("sam", NOON + 69), Ok(()));
    // Nobody else waits for that.
    assert_eq!(attempts.begin("samu", NOON + 69), Ok(()));
}

#[test]
fn attempts_are_forgotten_after_ten_minutes() {
    let attempts = Attempts::default();
    for _ in 0..10 {
        attempts.begin("sam", NOON).unwrap();
    }

    assert_eq!(attempts.begin("sam", NOON + 29), Err(Wait(1)));
    for _ in 0..10 {
        assert_eq!(attempts.begin("sam", NOON + 600), Ok(()));
    }
    assert_eq!(attempts.begin("sam", NOON + 600), Err(Wait(30)));
}

#[test]
fn who_signs_in_forgets_only_their_own_attempt() {
    let attempts = Attempts::default();
    // As often as they like.
    for _ in 0..50 {
        attempts.begin("sam", NOON).unwrap();
        attempts.succeeded("sam", NOON);
    }

    for _ in 0..9 {
        attempts.begin("sam", NOON).unwrap();
    }
    attempts.begin("sam", NOON + 1).unwrap();
    attempts.succeeded("sam", NOON + 1);
    // Someone else may be guessing: they do not get ten more.
    assert_eq!(attempts.begin("sam", NOON + 2), Ok(()));
    assert_eq!(attempts.begin("sam", NOON + 2), Err(Wait(30)));
}

#[test]
fn a_clock_that_was_wrong_keeps_nobody_out() {
    let attempts = Attempts::default();
    for _ in 0..10 {
        attempts.begin("sam", NOON + 1_000_000).unwrap();
    }

    assert_eq!(attempts.begin("sam", NOON), Ok(()));
}

#[test]
fn of_too_many_names_the_oldest_is_forgotten() {
    let attempts = Attempts::default();
    let fails = |name: &str, times: usize, at: i64| {
        for _ in 0..times {
            attempts.begin(name, at).unwrap();
        }
    };
    fails("first", 10, NOON);
    fails("second", 10, NOON + 1);
    // Tried again, so it is no longer the oldest.
    fails("first", 1, NOON + 30);
    for number in 2..MOST_NAMES {
        fails(&number.to_string(), 1, NOON + 31);
    }
    assert_eq!(attempts.begin("second", NOON + 30), Err(Wait(1)));

    fails("one more", 1, NOON + 31);

    assert_eq!(attempts.0.lock().unwrap().len(), MOST_NAMES);
    assert_eq!(attempts.begin("first", NOON + 31), Err(Wait(29)));
    assert_eq!(attempts.begin("second", NOON + 31), Ok(()));
}

#[test]
fn a_name_is_settled_in_one_spelling() {
    let settled = |name: &str| is_settled(&UserName::parse(name).unwrap());

    for name in [
        "sam",
        "l\u{e9}a",
        "\u{43c}\u{430}\u{448}\u{430}",
        "\u{7f8e}\u{54b2}",
    ] {
        assert!(settled(name), "{name}");
    }
    // An accent of its own, a ligature, a wide letter, a raised digit.
    for name in ["le\u{301}a", "\u{fb01}n", "\u{ff53}am", "sam\u{b2}"] {
        assert!(!settled(name), "{name:?}");
    }
}

/// A time for one test alone, which it can change. A `Clock` holds nothing of its own.
macro_rules! own_clock {
    ($time:ident, $clock:ident) => {
        static $time: AtomicI64 = AtomicI64::new(NOON);
        fn $clock() -> i64 {
            $time.load(Ordering::Relaxed)
        }
    };
}

/// A server whose sessions are of the day of `NOON`.
fn at_noon(data: (TempDir, Storage), clock: Clock) -> Server {
    let today = sessions::day(NOON);
    let set = format!("UPDATE session SET created_on = {today}, last_used_on = {today}");
    data.1.hold_database().execute_batch(&set).unwrap();
    serve_at(data, clock)
}

async fn anyone(server: &Server, method: Method, path: &str, body: &[u8]) -> Answer {
    send(&server.router, request(None, method, path, body)).await
}

async fn signs_in(server: &Server, user_name: &str, knows: &str) -> Answer {
    let sent = sign_in_as(user_name, knows).to_bytes();
    anyone(server, Method::POST, SESSION, &sent).await
}

/// A request with these cookies.
async fn with_cookie(server: &Server, cookie: &str, method: Method, path: &str) -> Answer {
    let mut asked = request(None, method, path, b"");
    let cookie = cookie.parse().unwrap();
    asked.headers_mut().insert(header::COOKIE, cookie);
    send(&server.router, asked).await
}

/// What a browser sends from now on after this answer.
fn cookie_in(answer: &Answer) -> String {
    let given = answer.1[header::SET_COOKIE].to_str().unwrap();
    assert!(given.contains("; Max-Age=7776000; "), "{given}");
    given.split_once(';').unwrap().0.to_owned()
}

fn state_in(answer: &Answer) -> &str {
    assert_eq!(answer.0, StatusCode::OK);
    assert_eq!(answer.1[header::CONTENT_TYPE], "application/json");
    assert_eq!(answer.1[header::CACHE_CONTROL], "no-store");
    std::str::from_utf8(&answer.2).unwrap()
}

/// All of it, with the real work of a password.
#[tokio::test]
async fn the_right_password_opens_a_session() {
    let server = serve(devices::empty());
    let state = anyone(&server, Method::GET, SESSION, b"").await;
    assert_eq!(state_in(&state), r#"{"state":"new"}"#);
    let sent = DRAFT.message(SETUP_CODE, &device_of("ada"));
    server.storage.set_up(&sent, stopped()).unwrap();
    let state = anyone(&server, Method::GET, SESSION, b"").await;
    assert_eq!(state_in(&state), r#"{"state":"signed_out"}"#);

    let user_name = UserName::parse("ada").unwrap();
    let ask = AskWork {
        user_name: user_name.clone(),
    };
    let (status, headers, body) = anyone(&server, Method::POST, WORK, &ask.to_bytes()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "application/octet-stream");
    let work = Work::from_bytes(&body).unwrap();
    let (proof, key) = from_password(&user_name, PASSWORD, &work).unwrap();
    let device = device_of("ada");
    let sign_in = SignIn {
        user_name,
        proof,
        device,
    };
    let answer = anyone(&server, Method::POST, SESSION, &sign_in.to_bytes()).await;

    assert_eq!(answer.0, StatusCode::OK);
    assert_eq!(answer.1[header::CACHE_CONTROL], "no-store");
    let cookie = cookie_in(&answer);
    let given = SignedIn::from_bytes(&answer.2).unwrap();
    let (household, member) = (given.household, given.member);
    let bundle = unlock(household, member, Means::Password, &key, &given.lock).unwrap();
    let state = with_cookie(&server, &cookie, Method::GET, SESSION).await;
    assert_eq!(state_in(&state), r#"{"state":"signed_in"}"#);
    let everything = with_cookie(&server, &cookie, Method::GET, "/api/household").await;
    let everything = Everything::from_bytes(&everything.2).unwrap();
    let kept = Kept {
        bundle,
        seen: Seen::default(),
    };
    let Ok((opened, _)) = kept.open(&everything) else {
        panic!("the household does not open")
    };
    let settings = opened.household.settings.unwrap();
    assert_eq!(settings.name, "Rue des Lilas");
}

#[tokio::test]
async fn a_wrong_password_and_an_unknown_name_get_the_same_answer() {
    let server = only_a();
    for (name, unknown) in [("ada", "nobody"), ("sam", "l\u{e9}onie")] {
        for attempt in 0..12 {
            let wrong = signs_in(&server, name, "nobody").await;

            assert_eq!(
                wrong,
                signs_in(&server, unknown, "nobody").await,
                "{attempt}"
            );
            let (status, error) = if attempt < 10 {
                (StatusCode::UNAUTHORIZED, "wrong_name_or_password")
            } else {
                (StatusCode::TOO_MANY_REQUESTS, "wait")
            };
            assert_refused(&wrong, status, error, name);
        }
        // Whoever has the name does not get in now either, so it does not show.
        let right = signs_in(&server, name, name).await;
        assert_eq!(right, signs_in(&server, unknown, "nobody").await);

        let work = async |name| {
            let user_name = UserName::parse(name).unwrap();
            let sent = AskWork { user_name }.to_bytes();
            let (status, headers, body) = anyone(&server, Method::POST, WORK, &sent).await;
            let work = Work::from_bytes(&body).unwrap();
            (status, headers, body.len(), work.memory_kib, work.passes)
        };
        assert_eq!(work(name).await, work(unknown).await);
    }
}

#[tokio::test]
async fn after_ten_failures_an_attempt_every_thirty_seconds() {
    own_clock!(TIME, clock);
    let server = at_noon(devices::only_a(), clock);
    for name in ["ada", "nobody"] {
        TIME.store(NOON, Ordering::Relaxed);
        for _ in 0..10 {
            let answer = signs_in(&server, name, "nobody").await;
            assert_eq!(answer.0, StatusCode::UNAUTHORIZED);
        }

        for (second, left) in [(0, "30"), (29, "1")] {
            TIME.store(NOON + second, Ordering::Relaxed);
            let answer = signs_in(&server, name, name).await;
            assert_refused(&answer, StatusCode::TOO_MANY_REQUESTS, "wait", name);
            assert_eq!(answer.1[header::RETRY_AFTER], left);
        }
        TIME.store(NOON + 30, Ordering::Relaxed);
        let answer = signs_in(&server, name, "nobody").await;
        assert_eq!(answer.0, StatusCode::UNAUTHORIZED);
        let answer = signs_in(&server, name, "nobody").await;
        assert_eq!(answer.0, StatusCode::TOO_MANY_REQUESTS);
    }
    // The right password at the right time.
    TIME.store(NOON + 60, Ordering::Relaxed);
    assert_eq!(signs_in(&server, "ada", "ada").await.0, StatusCode::OK);
    // Nobody else waited, and those who are signed in never do.
    assert_eq!(signs_in(&server, "sam", "sam").await.0, StatusCode::OK);
}

#[test]
fn many_attempts_at_once_are_not_free() {
    let runtime = Builder::new_multi_thread().enable_all().build().unwrap();
    let server = Arc::new(only_a());

    let attempts: Vec<_> = (0..50)
        .map(|_| {
            let server = server.clone();
            runtime.spawn(async move { signs_in(&server, "ada", "nobody").await.0 })
        })
        .collect();

    let answers = attempts
        .into_iter()
        .map(|one| runtime.block_on(one).unwrap());
    let tried = answers.filter(|status| *status == StatusCode::UNAUTHORIZED);
    assert_eq!(tried.count(), 10);
}

/// Two spellings of one name would be two names to the limit, and one to people.
#[tokio::test]
async fn a_name_that_is_not_settled_is_refused() {
    let server = only_a();
    let name = "le\u{301}a";
    let user_name = UserName::parse(name).unwrap();

    let ask = AskWork { user_name }.to_bytes();
    let answer = anyone(&server, Method::POST, WORK, &ask).await;
    assert_refused(&answer, StatusCode::BAD_REQUEST, "bad_request", WORK);
    for _ in 0..20 {
        let answer = signs_in(&server, name, "ada").await;
        assert_refused(&answer, StatusCode::BAD_REQUEST, "bad_request", SESSION);
    }
}

#[tokio::test]
async fn a_message_that_cannot_be_read_is_refused() {
    let server = only_a();
    let user_name = UserName::parse("ada").unwrap();
    let ask = AskWork { user_name }.to_bytes();
    for (path, body) in [(WORK, ask), (SESSION, sign_in_as("ada", "ada").to_bytes())] {
        let sends = async |body: &[u8]| anyone(&server, Method::POST, path, body).await;
        for broken in [
            &[][..],
            &[&[0][..], &body[1..]].concat(),
            &[&body, &[0][..]].concat(),
            &[0; 1024],
        ] {
            let answer = sends(broken).await;
            assert_refused(&answer, StatusCode::BAD_REQUEST, "bad_request", path);
        }
        let newer = sends(&[&[2], &body[1..]].concat()).await;
        assert_refused(&newer, StatusCode::CONFLICT, "too_new", path);
        let large = sends(&[0; 1025]).await;
        assert_refused(&large, StatusCode::PAYLOAD_TOO_LARGE, "too_large", path);
        // What a form of another site could send, if a browser lied about the site.
        let mut form = request(None, Method::POST, path, &body);
        let kind = "text/plain".parse().unwrap();
        form.headers_mut().insert(header::CONTENT_TYPE, kind);
        let answer = send(&server.router, form).await;
        assert_refused(&answer, StatusCode::BAD_REQUEST, "bad_request", path);
    }
}

/// A body of which nothing comes.
struct Never;

impl HttpBody for Never {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        Poll::Pending
    }
}

#[tokio::test(start_paused = true)]
async fn a_body_has_to_arrive_in_time() {
    let server = only_a();
    let strangers = OPEN_ADDRESSES
        .iter()
        .map(|one| (None, one.path, method_of(one), 10));
    let members = ADDRESSES
        .iter()
        .map(|one| (Some(ada()), one.path, method_of(one), 60));
    for (who, path, method, seconds) in strangers.chain(members) {
        let start = tokio::time::Instant::now();
        let path = filled(path, &id(SAM).to_string());
        let mut asked = request(who.as_ref(), method, &path, b"");
        *asked.body_mut() = Body::new(Never);

        let limit = std::time::Duration::from_secs(3600);
        let answer = tokio::time::timeout(limit, send(&server.router, asked)).await;

        let answer = answer.expect("it waits for ever");
        assert_refused(&answer, StatusCode::REQUEST_TIMEOUT, "too_slow", &path);
        assert_eq!(start.elapsed().as_secs(), seconds, "{path}");
    }
}

/// An honest request to each address for members.
async fn right_requests(server: &Server) -> Vec<(Method, String, Vec<u8>)> {
    let adas = look(server, &ada()).await;
    ADDRESSES
        .iter()
        .map(|address| {
            let body = match address.path {
                "/api/household" | SESSION => vec![],
                "/api/household/changes" => adas.remove(KIM).to_bytes(),
                "/api/household/older-keys" => mended().to_bytes(),
                "/api/household/record" => adas.time_zone("Asia/Tokyo").to_bytes(),
                "/api/members/{member}/record" => adas.away(SAM, true).to_bytes(),
                PASSWORD_LOCK => new_lock().to_bytes(),
                other => panic!("{other} is not known here"),
            };
            let path = filled(address.path, &id(SAM).to_string());
            (method_of(address), path, body)
        })
        .collect()
}

#[tokio::test]
async fn an_ended_session_is_refused_at_once() {
    let server = only_a();
    let requests = right_requests(&server).await;
    // Ada on another device.
    let cookie = cookie_in(&signs_in(&server, "ada", "ada").await);
    let signed_in = r#"{"state":"signed_in"}"#;
    let state = with_cookie(&server, &cookie, Method::GET, SESSION).await;
    assert_eq!(state_in(&state), signed_in);

    let answer = with_cookie(&server, &cookie, Method::DELETE, SESSION).await;

    assert_done(&answer);
    let taken = "__Host-ritournelle=; Max-Age=0; Path=/; Secure; HttpOnly; SameSite=Strict";
    assert_eq!(answer.1[header::SET_COOKIE], taken);
    // Another tab, which still has it.
    for (method, path, _) in &requests {
        let answer = with_cookie(&server, &cookie, method.clone(), path).await;
        assert_refused(&answer, StatusCode::UNAUTHORIZED, "not_signed_in", path);
    }
    let state = with_cookie(&server, &cookie, Method::GET, SESSION).await;
    assert_eq!(state_in(&state), r#"{"state":"signed_out"}"#);
    // The first device is still signed in.
    let state = ask(&server, &ada(), Method::GET, SESSION, b"").await;
    assert_eq!(state_in(&state), signed_in);
}

/// A body during which the session of its sender ends.
struct Ends {
    storage: Arc<Storage>,
    caller: Caller,
    body: Option<Bytes>,
}

impl HttpBody for Ends {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        let this = self.get_mut();
        Poll::Ready(this.body.take().map(|body| {
            this.storage.end_session(&this.caller).unwrap();
            Ok(Frame::data(body))
        }))
    }
}

#[tokio::test]
async fn a_session_that_ends_while_a_request_is_sent_changes_nothing() {
    for (number, address) in ADDRESSES.iter().enumerate() {
        let server = only_a();
        let (method, path, body) = right_requests(&server).await.remove(number);
        assert_eq!(method, method_of(address));
        let other = {
            // What is there once only the session is gone.
            let other = only_a();
            other.storage.end_session(&ada().caller()).unwrap();
            other
        };
        let mut asked = request(Some(&ada()), method, &path, b"");
        *asked.body_mut() = Body::new(Ends {
            storage: server.storage.clone(),
            caller: ada().caller(),
            body: Some(body.into()),
        });

        let answer = send(&server.router, asked).await;

        assert_refused(&answer, StatusCode::UNAUTHORIZED, "not_signed_in", &path);
        let stored = |server: &Server| server.storage.everything_stored(None);
        assert!(stored(&server) == stored(&other), "{path}");
    }
}

#[tokio::test]
async fn a_failing_database_is_not_a_missing_session() {
    let server = only_a();
    let mut requests = right_requests(&server).await;
    requests.push((Method::GET, SESSION.into(), vec![]));
    let sign_in = sign_in_as("ada", "ada").to_bytes();
    requests.push((Method::POST, SESSION.into(), sign_in));
    server.storage.break_sessions();

    for (method, path, body) in requests {
        let answer = ask(&server, &ada(), method, &path, &body).await;

        assert_refused(
            &answer,
            StatusCode::SERVICE_UNAVAILABLE,
            "unavailable",
            &path,
        );
        assert!(!answer.1.contains_key(header::SET_COOKIE), "{path}");
    }
}

#[tokio::test]
async fn the_cookie_comes_again_with_the_first_use_of_a_day() {
    own_clock!(TIME, clock);
    const DAY: i64 = 24 * 3600;
    let server = at_noon(devices::only_a(), clock);
    let requests = [
        (Method::GET, "/api/household", StatusCode::OK),
        (Method::GET, SESSION, StatusCode::OK),
        // Also if the answer is no.
        (Method::PUT, PASSWORD_LOCK, StatusCode::BAD_REQUEST),
    ];
    let nothing = |answer: &Answer| !answer.1.contains_key(header::SET_COOKIE);
    for (day, (method, path, status)) in (1..).zip(requests) {
        TIME.store(NOON + day * DAY, Ordering::Relaxed);

        let first = ask(&server, &ada(), method.clone(), path, b"").await;
        let second = ask(&server, &ada(), method, path, b"").await;

        assert_eq!((first.0, second.0), (status, status), "{path}");
        assert_eq!(cookie_in(&first), cookie_of(&ada().token()));
        assert!(nothing(&second), "{path}");
    }
    // Whoever leaves on a new day gets none back.
    TIME.store(NOON + 9 * DAY, Ordering::Relaxed);
    let answer = ask(&server, &ada(), Method::DELETE, SESSION, b"").await;
    let given = answer.1.get_all(header::SET_COOKIE).iter();
    let given: Vec<_> = given.map(|one| one.to_str().unwrap()).collect();
    assert_eq!(given.len(), 1);
    assert!(given[0].contains("=; Max-Age=0;"), "{given:?}");

    // Sam did not come for 90 days.
    TIME.store(NOON + 89 * DAY, Ordering::Relaxed);
    let state = ask(&server, &sam(), Method::GET, SESSION, b"").await;
    assert_eq!(state_in(&state), r#"{"state":"signed_in"}"#);
    TIME.store(NOON + (89 + 90) * DAY, Ordering::Relaxed);
    let state = ask(&server, &sam(), Method::GET, SESSION, b"").await;
    assert_eq!(state_in(&state), r#"{"state":"signed_out"}"#);
}

#[tokio::test]
async fn a_lock_replaced_is_the_one_of_the_next_sign_in() {
    let server = only_a();
    let lock = async |name| {
        let answer = signs_in(&server, name, name).await;
        SignedIn::from_bytes(&answer.2).unwrap().lock
    };
    let sams = lock("sam").await;

    let sent = new_lock().to_bytes();
    assert_done(&ask(&server, &ada(), Method::PUT, PASSWORD_LOCK, &sent).await);

    assert_eq!(lock("ada").await, new_lock().lock);
    assert_eq!(lock("sam").await, sams);
}
