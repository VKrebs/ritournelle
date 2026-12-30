//! The tests of `first_start`.

use axum::http::{Method, StatusCode, header};
use ritournelle_core::wire::{AskWork, CheckCode, Everything, Message, SetUp};

use super::*;
use crate::api::OPEN_ADDRESSES;
use crate::api::tests::{
    Answer, SESSION, SET_UP, SETUP_CODE_CHECK, Server, WORK, assert_done, assert_refused,
    method_of, only_a, request, send, serve, serve_new,
};
use crate::devices::{self, DRAFT, SETUP_CODE, device_of, sign_in_as};
use crate::storage::now;

const OTHER_CODE: &str = "ABCD-EFGH-JKMN-PQRT";

fn message() -> SetUp {
    DRAFT.message(SETUP_CODE, &device_of("ada"))
}

async fn posts(server: &Server, path: &str, message: &impl Message) -> Answer {
    let asked = request(None, Method::POST, path, &message.to_bytes());
    send(&server.router, asked).await
}

async fn checks(server: &Server, code: &str) -> Answer {
    let code = code.to_owned();
    posts(server, SETUP_CODE_CHECK, &CheckCode { code }).await
}

async fn sets_up(server: &Server, message: &SetUp) -> Answer {
    posts(server, SET_UP, message).await
}

async fn state(server: &Server) -> String {
    let answer = send(&server.router, request(None, Method::GET, SESSION, b"")).await;
    String::from_utf8(answer.2).unwrap()
}

/// All but the sessions, of which each answer opens one.
fn stored(server: &Server) -> Vec<String> {
    let mut stored = server.storage.everything_stored(None);
    stored.retain(|row| !row.starts_with("session "));
    stored
}

const NEW: &str = r#"{"state":"new"}"#;
const SIGNED_OUT: &str = r#"{"state":"signed_out"}"#;

fn assert_already_set_up(answer: &Answer, asked: &str) {
    assert_refused(answer, StatusCode::CONFLICT, "already_set_up", asked);
}

#[tokio::test]
async fn the_code_works_once() {
    let server = serve_new(devices::empty());
    assert_eq!(state(&server).await, NEW);
    // As often as someone checks it, and however they type it.
    for typed in [SETUP_CODE, "abcd efgh jkmn pqrs", "ABCDEFGHJKMNPQRS"] {
        assert_done(&checks(&server, typed).await);
    }

    let answer = sets_up(&server, &message()).await;

    assert_done(&answer);
    // Signed in, and the household is there.
    let mut asked = request(None, Method::GET, "/api/household", b"");
    let cookie = answer.1[header::SET_COOKIE].clone();
    asked.headers_mut().insert(header::COOKIE, cookie);
    let (status, _, everything) = send(&server.router, asked).await;
    assert_eq!(status, StatusCode::OK);
    let everything = Everything::from_bytes(&everything).unwrap();
    assert_eq!(everything.entries, [message().founding.entry]);
    assert_eq!(state(&server).await, SIGNED_OUT);
    // Neither to check nor to begin another household.
    let before = stored(&server);
    assert_already_set_up(&checks(&server, SETUP_CODE).await, "check");
    let other = devices::draft("bo").message(SETUP_CODE, &device_of("bo"));
    assert_already_set_up(&sets_up(&server, &other).await, "other");
    assert!(stored(&server) == before);
}

#[tokio::test]
async fn without_the_code_nothing_is_created() {
    let server = serve_new(devices::empty());
    for code in [
        "",
        OTHER_CODE,
        "ABCD-EFGH-JKMN-PQR",
        "ABCD-EFGH-JKMN-PQRS-T",
        "!",
    ] {
        let refused = (StatusCode::FORBIDDEN, "wrong_code");
        assert_refused(&checks(&server, code).await, refused.0, refused.1, code);
        // Whether the rest is right is not told.
        let mut broken = message();
        broken.recovery_lock.pop();
        for mut sent in [message(), broken] {
            sent.code = code.into();
            assert_refused(&sets_up(&server, &sent).await, refused.0, refused.1, code);
        }
    }
    assert_eq!(state(&server).await, NEW);
    assert_eq!(stored(&server), Vec::<String>::new());
    // The right one still works.
    assert_done(&sets_up(&server, &message()).await);
}

/// It was set up when it started, or is started again.
#[tokio::test]
async fn a_server_with_an_account_has_no_code() {
    let (folder, storage) = devices::empty();
    let (kept, code) = FirstStart::begin(&storage).unwrap();
    let code = code.unwrap();
    assert!(kept.knows(&code.to_string()));
    // Another start, another code.
    let (_, other) = FirstStart::begin(&storage).unwrap();
    assert_ne!(other.unwrap().to_string(), code.to_string());
    storage.set_up(&message(), now()).unwrap();

    let (kept, code) = FirstStart::begin(&storage).unwrap();

    assert!(code.is_none());
    assert!(!kept.knows(SETUP_CODE) && !kept.knows(""));
    // Not even the one who set it up, who has a password by now.
    let server = serve((folder, storage));
    assert_already_set_up(&sets_up(&server, &message()).await, "again");
    assert_already_set_up(&checks(&server, SETUP_CODE).await, "check");
}

#[test]
fn of_two_set_ups_at_once_one_wins() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let other = devices::draft("bo");
    for _ in 0..10 {
        let server = std::sync::Arc::new(serve_new(devices::empty()));
        let sent = [
            message(),
            other.message(SETUP_CODE, &device_of("bo")),
            message(),
            other.message(SETUP_CODE, &device_of("bo")),
        ];

        let sent = sent.map(|sent| {
            let server = server.clone();
            runtime.spawn(async move { sets_up(&server, &sent).await })
        });

        let [ada, bo, ada_again, bo_again] = sent.map(|answer| runtime.block_on(answer).unwrap());
        // Each of them sent it twice, which makes no difference.
        assert_eq!((ada.0, bo.0), (ada_again.0, bo_again.0));
        let (won, lost) = if ada.0 == StatusCode::NO_CONTENT {
            (ada, bo)
        } else {
            (bo, ada)
        };
        assert_done(&won);
        assert_already_set_up(&lost, "the second");
        let accounts = stored(&server);
        let accounts = accounts.iter().filter(|row| row.starts_with("account "));
        assert_eq!(accounts.count(), 1);
    }
}

#[tokio::test]
async fn a_set_up_sent_again_is_answered_and_not_done_twice() {
    let server = serve_new(devices::empty());
    assert_done(&sets_up(&server, &message()).await);
    let before = stored(&server);

    let answer = sets_up(&server, &message()).await;

    assert_done(&answer);
    let cookie = answer.1[header::SET_COOKIE].to_str().unwrap();
    assert!(cookie.starts_with("__Host-ritournelle=") && !cookie.contains("=;"));
    assert!(stored(&server) == before);

    // Everything has to fit: the code, the password, the name and the founding.
    let other = || devices::draft("bo").message(SETUP_CODE, &device_of("bo"));
    let mut wrong = [message(), message(), message(), message()];
    wrong[0].code = OTHER_CODE.into();
    wrong[1].proof = other().proof;
    wrong[2].user_name = other().user_name;
    wrong[3].founding = other().founding;
    let sessions = || server.storage.everything_stored(None).len();
    let count = sessions();
    for (number, sent) in wrong.iter().enumerate() {
        let answer = sets_up(&server, sent).await;
        assert_already_set_up(&answer, &number.to_string());
        assert!(!answer.1.contains_key(header::SET_COOKIE));
    }
    assert_eq!(sessions(), count);
}

/// Whoever knows the code and the founding could try passwords here, without the limit
/// of signing in.
#[tokio::test]
async fn a_set_up_sent_again_counts_as_an_attempt_to_sign_in() {
    let server = serve_new(devices::empty());
    assert_done(&sets_up(&server, &message()).await);
    // An honest device may repeat it as often as it has to.
    for _ in 0..12 {
        assert_done(&sets_up(&server, &message()).await);
    }

    let mut wrong = message();
    wrong.proof = devices::proof_of("nobody");
    for number in 0..11 {
        let answer = sets_up(&server, &wrong).await;
        if number < 10 {
            assert_already_set_up(&answer, &number.to_string());
        } else {
            assert_refused(&answer, StatusCode::TOO_MANY_REQUESTS, "wait", SET_UP);
        }
    }

    let answer = sets_up(&server, &message()).await;
    assert_refused(&answer, StatusCode::TOO_MANY_REQUESTS, "wait", SET_UP);
    assert_eq!(answer.1[header::RETRY_AFTER], "30");
    // The same count, wherever someone tries.
    let answer = posts(&server, SESSION, &sign_in_as("ada", "ada")).await;
    assert_refused(&answer, StatusCode::TOO_MANY_REQUESTS, "wait", SESSION);
}

#[tokio::test]
async fn a_set_up_that_fails_halfway_leaves_nothing() {
    let server = serve_new(devices::empty());
    // The last thing that is written.
    let refuse = "CREATE TRIGGER refuse BEFORE INSERT ON session
                  BEGIN SELECT RAISE(ABORT, 'no'); END";
    server
        .storage
        .hold_database()
        .execute_batch(refuse)
        .unwrap();

    let answer = sets_up(&server, &message()).await;

    let unavailable = (StatusCode::SERVICE_UNAVAILABLE, "unavailable");
    assert_refused(&answer, unavailable.0, unavailable.1, SET_UP);
    assert_eq!(stored(&server), Vec::<String>::new());
    assert_eq!(state(&server).await, NEW);
    // The code is not used up.
    let again = "DROP TRIGGER refuse";
    server.storage.hold_database().execute_batch(again).unwrap();
    assert_done(&sets_up(&server, &message()).await);
}

#[tokio::test]
async fn nobody_can_register_uninvited() {
    // Set up long ago, and just now with the code still known.
    let just_now = serve_new(devices::empty());
    assert_done(&sets_up(&just_now, &message()).await);
    for server in [only_a(), just_now] {
        let before = server.storage.everything_stored(None);
        for address in OPEN_ADDRESSES {
            let new = "zoe";
            let user_name = || sign_in_as(new, new).user_name;
            let set_up = devices::draft("bo").message(SETUP_CODE, &device_of("bo"));
            let code = SETUP_CODE.to_owned();
            let expected = match (method_of(address), address.path) {
                (Method::GET, SESSION) => continue,
                (_, SESSION) => StatusCode::UNAUTHORIZED,
                (_, WORK) => StatusCode::OK,
                _ => StatusCode::CONFLICT,
            };
            for body in [
                sign_in_as(new, new).to_bytes(),
                AskWork {
                    user_name: user_name(),
                }
                .to_bytes(),
                CheckCode { code }.to_bytes(),
                set_up.to_bytes(),
            ] {
                let asked = request(None, Method::POST, address.path, &body);
                let (status, headers, _) = send(&server.router, asked).await;
                // Each address reads one of them.
                let refused = [StatusCode::BAD_REQUEST, StatusCode::PAYLOAD_TOO_LARGE];
                assert!(status == expected || refused.contains(&status), "{status}");
                assert!(
                    !headers.contains_key(header::SET_COOKIE),
                    "{}",
                    address.path
                );
            }
        }
        assert!(server.storage.everything_stored(None) == before);
    }
}

#[tokio::test]
async fn a_set_up_fits_into_its_body_and_much_more_does_not() {
    let server = serve_new(devices::empty());
    // The names could be longer, at four bytes for each character.
    let longest = message().to_bytes().len() + 4 * (64 + 64 + 60);
    let limit = 32 * 1024;
    assert!(longest <= limit, "{longest}");

    for (length, status) in [
        (limit, StatusCode::BAD_REQUEST),
        (limit + 1, StatusCode::PAYLOAD_TOO_LARGE),
    ] {
        let asked = request(None, Method::POST, SET_UP, &vec![0; length]);
        assert_eq!(send(&server.router, asked).await.0, status);
    }
}

#[test]
fn the_code_is_said_in_three_short_lines() {
    let code = SetupCode::read(SETUP_CODE).unwrap();

    let said = text(&code);

    assert_eq!(said.lines().count(), 3, "{said}");
    assert!(said.ends_with('\n'));
    assert_eq!(said.lines().nth(1), Some("    ABCD-EFGH-JKMN-PQRS"));
    assert!(said.lines().all(|line| line.len() <= 100), "{said}");
}
