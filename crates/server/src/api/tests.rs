//! The tests of `api`, with devices that make what they send with `core`.

use std::convert::Infallible;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, mpsc};
use std::task::{Context, Poll};
use std::thread;
use std::time::Duration;

use axum::body::{Body, HttpBody, to_bytes};
use axum::http::{Method, Request, header};
use axum::routing::get;
use http_body::Frame;
use ritournelle_core::device::Seen;
use ritournelle_core::keys::{self, HouseholdKey};
use ritournelle_core::record::{Given, Unread};
use ritournelle_core::roster::{Entry, Refused as ListRefused, RosterChange, SignedEntry};
use ritournelle_core::wire::{AskWork, Everything, NotOpened, PasswordLock, SignIn};
use ritournelle_core::{Change, Household, Role};
use tempfile::TempDir;
use tokio::runtime::Builder;
use tower::ServiceExt;
use tracing::dispatcher;

use super::*;
use crate::devices::{
    self, A, ADA, B, BO, CLEO, DEE, Device, KIM, LINK, Look, NEW, OPEN, SAM, THEIRS, UNKNOWN, ada,
    alone, change_time_zone, cookie_of, forge, id, keys_of, link_of, mended, new_keys_of, sam,
    time_zone_of,
};
use crate::storage::now;
use crate::{log, sessions, web};

/// With what a browser says where a request comes from.
const SITE: &str = "sec-fetch-site";

const HOUSEHOLD: &str = "/api/household";
const CHANGES: &str = "/api/household/changes";
const RECORD: &str = "/api/household/record";
const OLDER_KEYS: &str = "/api/household/older-keys";
pub const SESSION: &str = "/api/session";
pub const WORK: &str = "/api/session/work";
pub const SETUP_CODE_CHECK: &str = "/api/setup/code";
pub const SET_UP: &str = "/api/setup";
pub const PASSWORD_LOCK: &str = "/api/account/password-lock";

/// One time for all servers of these tests: it stays the moment at which it was first
/// asked for. Two servers are compared by all that they store.
pub fn stopped() -> i64 {
    static STOPPED: LazyLock<i64> = LazyLock::new(now);
    *STOPPED
}

pub struct Server {
    pub router: Router,
    pub storage: Arc<Storage>,
    pub folder: TempDir,
}

pub fn serve(data: (TempDir, Storage)) -> Server {
    serve_at(data, stopped)
}

pub fn serve_at(data: (TempDir, Storage), clock: Clock) -> Server {
    serve_with(data, clock, FirstStart::default())
}

/// A server that nobody has set up, which said `devices::SETUP_CODE`.
pub fn serve_new(data: (TempDir, Storage)) -> Server {
    serve_with(data, stopped, FirstStart::with(devices::SETUP_CODE))
}

fn serve_with(
    (folder, storage): (TempDir, Storage),
    clock: Clock,
    first_start: FirstStart,
) -> Server {
    let storage = Arc::new(storage);
    let router = web::router_with(
        storage.clone(),
        |_| None,
        "https://example.org/",
        sessions::identify,
        clock,
        first_start,
    );
    Server {
        router,
        storage,
        folder,
    }
}

pub fn only_a() -> Server {
    serve(devices::only_a())
}

/// With household B beside A.
pub fn server() -> Server {
    serve(devices::a_and_b())
}

pub type Answer = (StatusCode, HeaderMap, Vec<u8>);

/// A request by a member, or by nobody, with the bytes of a message.
pub fn request(who: Option<&Device>, method: Method, path: &str, body: &[u8]) -> Request<Body> {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header(SITE, "same-origin")
        .header(header::CONTENT_TYPE, BYTES);
    if let Some(device) = who {
        request = request.header(header::COOKIE, cookie_of(&device.token()));
    }
    request.body(Body::from(body.to_owned())).unwrap()
}

pub async fn send(router: &Router, request: Request<Body>) -> Answer {
    let response = router.clone().oneshot(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let body = to_bytes(body, usize::MAX).await.unwrap();
    (parts.status, parts.headers, body.to_vec())
}

pub async fn ask(server: &Server, who: &Device, method: Method, path: &str, body: &[u8]) -> Answer {
    send(&server.router, request(Some(who), method, path, body)).await
}

async fn change(server: &Server, who: &Device, submitted: &Submitted) -> Answer {
    ask(server, who, Method::POST, CHANGES, &submitted.to_bytes()).await
}

async fn put(server: &Server, who: &Device, path: &str, record: &SealedRecord) -> Answer {
    ask(server, who, Method::PUT, path, &record.to_bytes()).await
}

/// What the device of a member shows, from what this server gives it.
pub async fn look(server: &Server, who: &Device) -> Look {
    let (status, headers, body) = ask(server, who, Method::GET, HOUSEHOLD, b"").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], BYTES);
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    who.takes(Everything::from_bytes(&body).unwrap())
}

fn record_of(member: u8) -> String {
    format!("/api/members/{}/record", id(member))
}

pub fn assert_done(answer: &Answer) {
    let error = String::from_utf8_lossy(&answer.2);
    assert_eq!(answer.0, StatusCode::NO_CONTENT, "{error}");
    assert_eq!(answer.1[header::CACHE_CONTROL], "no-store");
}

pub fn assert_refused(answer: &Answer, status: StatusCode, error: &str, asked: &str) {
    let body = String::from_utf8_lossy(&answer.2);
    assert_eq!(body, format!(r#"{{"error":"{error}"}}"#), "{asked}");
    assert_eq!(answer.0, status, "{asked}");
    assert_eq!(answer.1[header::CACHE_CONTROL], "no-store", "{asked}");
    let kind = &answer.1[header::CONTENT_TYPE];
    assert_eq!(kind, "application/json", "{asked}");
}

pub fn method_of<H>(address: &Address<H>) -> Method {
    [Method::GET, Method::PUT, Method::DELETE, Method::POST]
        .into_iter()
        .find(|method| MethodFilter::try_from(method.clone()).unwrap() == address.method)
        .unwrap()
}

/// The names between `{` and `}`.
fn placeholders(path: &str) -> Vec<&str> {
    path.split('{')
        .skip(1)
        .map(|rest| rest.split_once('}').unwrap().0)
        .collect()
}

pub fn filled(path: &str, with: &str) -> String {
    placeholders(path)
        .iter()
        .fold(path.to_owned(), |path, name| {
            path.replace(&format!("{{{name}}}"), with)
        })
}

/// What an honest app of Ada's sends, to be changed by one that is not.
struct Honest {
    entry: Entry,
    /// Forgets Kim, who has no lock: all others stay.
    removal: Submitted,
    /// Sam's.
    record: SealedRecord,
}

impl Honest {
    fn new(adas: &Look) -> Self {
        Self {
            entry: adas.role(SAM, Role::Manager).entry.read().unwrap(),
            removal: adas.forget(KIM),
            record: adas.away(SAM, true),
        }
    }

    /// An entry that follows the present list, by `by` and signed by them, whatever
    /// it says.
    fn entry(&self, by: &Device, change: impl FnOnce(&mut Entry)) -> SignedEntry {
        let mut entry = self.entry.clone();
        entry.by = id(by.member);
        change(&mut entry);
        forge(&entry, by.secret)
    }
}

/// Every place where a request to an address can name something: what it is, the
/// path, and the body with `X` there, by a member of A who may be a changed app.
/// A new address needs its lines here.
fn places(
    address: &Address<Handler>,
    honest: &Honest,
    by: &Device,
    x: Id,
) -> Vec<(&'static str, String, Vec<u8>)> {
    let path = address.path;
    let named = |x: Id| filled(path, &x.to_string());
    let of = |x: Id| SealedRecord {
        slot: Slot::Member(x),
        ..honest.record.clone()
    };
    match path {
        HOUSEHOLD => vec![("nothing", path.into(), vec![])],
        OLDER_KEYS => vec![("nothing", path.into(), mended().to_bytes())],
        SESSION => vec![("nothing", path.into(), vec![])],
        PASSWORD_LOCK => vec![("nothing", path.into(), new_lock().to_bytes())],
        RECORD => vec![("the body", path.into(), of(x).to_bytes())],
        "/api/members/{member}/record" => vec![
            ("path and body", named(x), of(x).to_bytes()),
            ("the path", named(x), of(id(SAM)).to_bytes()),
            ("the body", named(id(SAM)), of(x).to_bytes()),
        ],
        CHANGES => changes_with(honest, by, x)
            .into_iter()
            .map(|(place, submitted)| (place, path.into(), submitted.to_bytes()))
            .collect(),
        _ => panic!("{path} is not known to the isolation test"),
    }
}

/// The keys of whoever sends it, locked again.
pub fn new_lock() -> PasswordLock {
    let lock = devices::lock_of("new", "password");
    PasswordLock { lock }
}

/// A change with `x` in each place of each kind, everything else being right.
fn changes_with(honest: &Honest, by: &Device, x: Id) -> Vec<(&'static str, Submitted)> {
    let with = |change: RosterChange| alone(honest.entry(by, |entry| entry.change = change));
    let public = link_of(A, LINK).public();
    let first = |x: Id| SealedRecord {
        slot: Slot::Member(x),
        version: 1,
        ..honest.record.clone()
    };
    let invite = |invitation: Id, to: Option<Id>, holder: Id| Submitted {
        locks: vec![(holder, vec![0; keys::LOCK])],
        ..with(RosterChange::Invite {
            invitation,
            to,
            public: public.clone(),
            expires_at: now() + 3600,
        })
    };
    let add = |member: Id, record: Id| Submitted {
        record: Some(first(record)),
        ..with(RosterChange::Add { member })
    };
    let removal = &honest.removal;
    let remove = |of: Id| Submitted {
        entry: honest.entry(by, |entry| {
            entry.change = RosterChange::Remove { of };
            entry.key = removal.entry.read().unwrap().key;
        }),
        ..removal.clone()
    };
    let mut one_more = remove(id(KIM));
    one_more.locks.push((x, vec![0; keys::LOCK]));
    let mut instead = remove(id(KIM));
    instead.locks[1].0 = x;
    let (new, member) = (id(NEW), id(by.member));
    vec![
        (
            "the household",
            alone(honest.entry(by, |entry| entry.household = x)),
        ),
        ("the author", alone(honest.entry(by, |entry| entry.by = x))),
        (
            "founding",
            with(RosterChange::Found {
                member: x,
                public: public.clone(),
            }),
        ),
        ("adding", add(x, x)),
        ("the record of another", add(new, x)),
        ("inviting", invite(x, None, x)),
        ("inviting someone here", invite(new, Some(x), new)),
        ("the lock of an invitation", invite(new, None, x)),
        (
            "cancelling",
            with(RosterChange::CancelInvitation { invitation: x }),
        ),
        (
            "joining",
            with(RosterChange::Join {
                invitation: x,
                member,
                public: public.clone(),
            }),
        ),
        (
            "joining as",
            with(RosterChange::Join {
                invitation: id(OPEN),
                member: x,
                public: public.clone(),
            }),
        ),
        (
            "a role",
            with(RosterChange::ChangeRole {
                of: x,
                to: Role::Manager,
            }),
        ),
        ("removing", remove(x)),
        ("a lock too many", one_more),
        ("a lock instead of another", instead),
    ]
}

/// The identifiers of B that A does not have too: its own, and those of its
/// members and of its invitation.
const OF_B: [u8; 5] = [B, BO, CLEO, DEE, THEIRS];

#[tokio::test]
async fn no_address_reveals_another_household() {
    let (mut without, mut with) = (only_a(), server());
    let honest = Honest::new(&look(&without, &ada()).await);
    let before = with.storage.everything_stored(Some(id(B)));
    for address in ADDRESSES {
        let method = method_of(address);
        for who in [ada(), sam()] {
            let nothing = places(address, &honest, &who, id(UNKNOWN));
            let theirs = OF_B.map(|theirs| places(address, &honest, &who, id(theirs)));
            for (number, (place, path, body)) in nothing.iter().enumerate() {
                // What a server without B answers to what nobody has.
                let expected = ask(&without, &who, method.clone(), path, body).await;
                let stores = expected.0 == StatusCode::NO_CONTENT;
                if stores {
                    without = only_a();
                }

                let theirs = theirs.iter().map(|places| &places[number]);
                for (_, path, body) in theirs.chain([&nothing[number]]) {
                    let answer = ask(&with, &who, method.clone(), path, body).await;

                    let asked = format!("{place} at {path} by {:x}", who.member);
                    assert_eq!(answer, expected, "{asked}");
                    if stores {
                        let stored = with.storage.everything_stored(Some(id(B)));
                        assert!(stored == before, "{asked}");
                        with = server();
                    }
                }
            }
        }
    }
    assert!(with.storage.everything_stored(Some(id(B))) == before);
}

/// With what is the caller's own everything succeeds, so that the above does not
/// pass because everything is refused. B has members and an invitation with the
/// same identifiers: they stay as they are, and nothing of B is in an answer.
#[tokio::test]
async fn what_is_done_in_one_household_stays_there() {
    let without = only_a();
    let adas = look(&without, &ada()).await;
    let new = new_keys_of(A, ADA);
    let own = [
        (Method::GET, HOUSEHOLD.into(), vec![]),
        (
            Method::PUT,
            RECORD.into(),
            adas.time_zone("Asia/Tokyo").to_bytes(),
        ),
        (Method::PUT, record_of(SAM), adas.away(SAM, true).to_bytes()),
        (
            Method::PUT,
            record_of(KIM),
            adas.name(KIM, "Kimmy").to_bytes(),
        ),
        (
            Method::POST,
            CHANGES.into(),
            adas.add(NEW, "Lee").to_bytes(),
        ),
        (
            Method::POST,
            CHANGES.into(),
            adas.role(SAM, Role::Manager).to_bytes(),
        ),
        (Method::POST, CHANGES.into(), adas.cancel(OPEN).to_bytes()),
        (Method::POST, CHANGES.into(), adas.remove(SAM).to_bytes()),
        (Method::POST, CHANGES.into(), adas.forget(SAM).to_bytes()),
        (Method::POST, CHANGES.into(), adas.forget(KIM).to_bytes()),
        (Method::POST, CHANGES.into(), adas.renew(new).to_bytes()),
        (Method::POST, OLDER_KEYS.into(), mended().to_bytes()),
        (Method::PUT, PASSWORD_LOCK.into(), new_lock().to_bytes()),
        (Method::DELETE, SESSION.into(), vec![]),
    ];
    for address in ADDRESSES {
        let (path, method) = (
            filled(address.path, &id(SAM).to_string()),
            method_of(address),
        );
        let tried = own.iter().any(|(m, p, _)| *m == method && *p == path);
        assert!(tried, "{method} {path}");
    }
    for (method, path, body) in own {
        let (without, with) = (only_a(), server());
        let before = with.storage.everything_stored(Some(id(B)));

        let expected = ask(&without, &ada(), method.clone(), &path, &body).await;
        let answer = ask(&with, &ada(), method.clone(), &path, &body).await;

        assert!(answer.0.is_success(), "{method} {path}: {answer:?}");
        assert!(answer == expected, "{method} {path}");
        let stored = |server: &Server, of| server.storage.everything_stored(Some(id(of)));
        assert!(stored(&with, A) == stored(&without, A), "{method} {path}");
        assert!(stored(&with, B) == before, "{method} {path}");
    }
}

#[tokio::test]
async fn a_badly_written_identifier_is_like_an_unknown_one() {
    let server = server();
    let adas = look(&server, &ada()).await;
    let before = server.storage.everything_stored(None);
    for address in ADDRESSES {
        if placeholders(address.path).is_empty() {
            continue;
        }
        let bad = [
            "nothing".into(),
            "%FF".into(),
            id(SAM).to_string().to_uppercase(),
        ];
        for who in [ada(), sam()] {
            for record in [SAM, 0] {
                let record = SealedRecord {
                    slot: Slot::Member(id(record)),
                    ..adas.away(SAM, true)
                };
                // Zeros stand for what cannot be read, and nobody has them.
                let zeros = filled(address.path, &id(0).to_string());
                let expected = put(&server, &who, &zeros, &record).await;
                assert!(expected.0.is_client_error());
                for bad in &bad {
                    let path = filled(address.path, bad);

                    let answer = put(&server, &who, &path, &record).await;

                    assert_eq!(answer, expected, "{path}");
                }
            }
        }
    }
    assert!(server.storage.everything_stored(None) == before);
}

/// Someone who adds an address has to say here that the whole internet may use it, or
/// ask for a member.
#[test]
fn every_address_is_for_members_or_open_on_purpose() {
    let open = OPEN_ADDRESSES.iter();
    let open: Vec<_> = open.map(|one| (method_of(one), one.path)).collect();
    let on_purpose = [
        (Method::GET, SESSION),
        (Method::POST, SESSION),
        (Method::POST, WORK),
        (Method::POST, SETUP_CODE_CHECK),
        (Method::POST, SET_UP),
    ];
    assert_eq!(open, on_purpose);

    // Without spaces, so that the layout does not matter.
    let without_spaces = |source: &str| -> String { source.split_whitespace().collect() };
    let web = without_spaces(include_str!("../web.rs"));
    let (web, _tests) = web.split_once("#[cfg(test)]modtests{").unwrap();
    let api = without_spaces(include_str!("../api.rs"));
    // All that adds an address, and what these two do beside that.
    let allowed = [
        (
            web,
            &[
                r#".route("/api/health",get(health))"#,
                r#".route("/api/about",get(about_this_server))"#,
                ".merge(api::routes(storage.clone(),identify,clock,first_start))",
                ".fallback(other)",
            ][..],
        ),
        (
            &api,
            &[
                "foraddressinADDRESSES{",
                "foraddressinOPEN_ADDRESSES{",
                "router.route(address.path,on(address.method,route).route_layer(limit))",
                "router.route(address.path,on(address.method,route).route_layer(limit))",
            ],
        ),
    ];
    for (source, allowed) in allowed {
        let mut rest = source.to_owned();
        for named in allowed {
            assert!(rest.contains(named), "{named}");
            rest = rest.replacen(named, "", 1);
        }
        assert_adds_nothing(&rest);
    }
    for source in [
        include_str!("../first_start.rs"),
        include_str!("../sessions.rs"),
        include_str!("../sign_in.rs"),
        include_str!("../protection.rs"),
    ] {
        let source = without_spaces(source);
        assert_adds_nothing(source.split("#[cfg(test)]modtests").next().unwrap());
    }
}

fn assert_adds_nothing(source: &str) {
    for adds in ["route", "nest", "merge", "fallback"] {
        for call in [format!(".{adds}"), format!("::{adds}")] {
            assert!(!source.contains(&call), "an address is added with {call}");
        }
    }
}

#[test]
fn an_address_has_one_placeholder_at_most() {
    for address in ADDRESSES {
        // Only the first one is read.
        assert!(placeholders(address.path).len() <= 1, "{}", address.path);
    }
}

#[tokio::test]
async fn no_address_answers_without_a_caller() {
    let server = server();
    let good = look(&server, &ada()).await.role(SAM, Role::Manager);
    let too_large = vec![0; MOST_BODY + 1];
    for address in ADDRESSES {
        for name in [id(SAM).to_string(), "%FF".to_owned()] {
            for body in [&good.to_bytes()[..], b"nonsense", &too_large] {
                let path = filled(address.path, &name);

                let asked = request(None, method_of(address), &path, body);
                let answer = send(&server.router, asked).await;

                assert_refused(&answer, StatusCode::UNAUTHORIZED, "not_signed_in", &path);
            }
        }
    }
}

#[tokio::test]
async fn the_running_program_takes_only_the_cookie_of_a_session() {
    let server = server();
    let router = web::router(
        server.storage.clone(),
        |_| None,
        "https://example.org/",
        FirstStart::default(),
    );
    let stranger = Device {
        member: UNKNOWN,
        ..ada()
    };
    for address in ADDRESSES {
        let path = filled(address.path, &id(SAM).to_string());
        for who in [None, Some(&stranger)] {
            let asked = request(who, method_of(address), &path, b"");

            let answer = send(&router, asked).await;

            assert_refused(&answer, StatusCode::UNAUTHORIZED, "not_signed_in", &path);
        }
    }
    let asked = request(Some(&ada()), Method::GET, HOUSEHOLD, b"");
    assert_eq!(send(&router, asked).await.0, StatusCode::OK);
}

#[tokio::test]
async fn a_household_lives_through_the_addresses() {
    let folder = tempfile::tempdir().unwrap();
    let storage = Storage::open(folder.path()).unwrap();
    let ada = Device::founds(&storage, A, ADA, "ada");
    let server = serve((folder, storage));

    // Ada adds Kim by name, and invites Sam, who comes in and names himself.
    let adas = look(&server, &ada).await;
    assert_done(&change(&server, &ada, &adas.add(KIM, "Kim")).await);
    assert_done(&put(&server, &ada, RECORD, &adas_settings(&server, &ada).await).await);
    let adas = look(&server, &ada).await;
    assert_done(&change(&server, &ada, &adas.invite(LINK, None)).await);
    let sam = ada.joins(&server.storage, [LINK, SAM], "sam");
    let sams = look(&server, &sam).await;
    let path = record_of(SAM);
    assert_done(&put(&server, &sam, &path, &sams.name(SAM, "Sam")).await);

    // Another name for Kim, and Sam goes away.
    let adas = look(&server, &ada).await;
    let kim = adas.name(KIM, "Kimmy");
    assert_done(&put(&server, &ada, &record_of(KIM), &kim).await);
    assert_done(&put(&server, &ada, &path, &adas.away(SAM, true)).await);
    let sams = look(&server, &sam).await;
    assert_eq!(sams.name_of(KIM), Some("Kimmy"));
    assert_eq!(sams.name_of(SAM), Some("Sam"));
    assert!(sams.member(SAM).away);
    let zone = time_zone_of(&sams.opened.household);
    assert_eq!(zone, Some("Europe/Paris"));

    // Sam is removed. His name stays, and what comes next is sealed anew.
    let adas = look(&server, &ada).await;
    assert_done(&change(&server, &ada, &adas.remove(SAM)).await);
    let refused = ask(&server, &sam, Method::GET, HOUSEHOLD, b"").await;
    assert_refused(
        &refused,
        StatusCode::UNAUTHORIZED,
        "not_signed_in",
        "removed",
    );
    let adas = look(&server, &ada).await;
    assert_eq!(adas.name_of(SAM), Some("Sam"));
    assert!(!adas.member(SAM).present);
    assert_done(&put(&server, &ada, RECORD, &adas.time_zone("Asia/Tokyo")).await);

    let adas = look(&server, &ada).await;
    let household = &adas.opened.household;
    assert_eq!(time_zone_of(household), Some("Asia/Tokyo"));
    // Ada never wrote a name.
    let missing = (Slot::Member(id(ADA)), Unread::Missing);
    assert_eq!(household.ignored, [missing]);
    let keys: Vec<_> = adas.everything.records.iter().map(|one| one.key).collect();
    // The household's was written after the removal, the others after Sam came in.
    assert_eq!(keys, [3, 2, 2]);
}

async fn adas_settings(server: &Server, ada: &Device) -> SealedRecord {
    look(server, ada).await.time_zone("Europe/Paris")
}

/// What an app writes that takes its member for a manager.
fn as_a_manager(look: &Look, adas: &Look, change: Change) -> SealedRecord {
    let mut roster = look.opened.roster.clone();
    let promoted = adas.role(look.device.member, Role::Manager).entry;
    roster.accept(&promoted).unwrap();
    look.record_in(&roster, change)
}

#[tokio::test]
async fn a_member_cannot_replace_the_households_settings() {
    let server = only_a();
    let (adas, sams) = (look(&server, &ada()).await, look(&server, &sam()).await);
    let zone = change_time_zone("Asia/Tokyo");
    let before = server.storage.everything_stored(None);

    let answer = put(&server, &sam(), RECORD, &as_a_manager(&sams, &adas, zone)).await;

    assert_refused(&answer, StatusCode::FORBIDDEN, "not_a_manager", RECORD);
    assert!(server.storage.everything_stored(None) == before);
}

#[tokio::test]
async fn a_member_cannot_replace_another_members_record() {
    let server = only_a();
    let (adas, sams) = (look(&server, &ada()).await, look(&server, &sam()).await);
    let before = server.storage.everything_stored(None);

    for of in [ADA, KIM] {
        let away = Change::Away {
            of: id(of),
            away: true,
        };
        let record = as_a_manager(&sams, &adas, away);
        let answer = put(&server, &sam(), &record_of(of), &record).await;
        assert_refused(&answer, StatusCode::FORBIDDEN, "not_a_manager", "away");
        // Not by the path of their own either.
        let answer = put(&server, &sam(), &record_of(SAM), &record).await;
        assert_refused(&answer, StatusCode::BAD_REQUEST, "bad_request", "path");
        let answer = put(&server, &sam(), RECORD, &record).await;
        assert_refused(&answer, StatusCode::BAD_REQUEST, "bad_request", "path");
    }

    assert!(server.storage.everything_stored(None) == before);
}

#[tokio::test]
async fn devices_ignore_what_a_tampered_server_accepted() {
    let server = only_a();
    let (adas, sams) = (look(&server, &ada()).await, look(&server, &sam()).await);
    let zone = change_time_zone("Asia/Tokyo");
    let away = Change::Away {
        of: id(ADA),
        away: true,
    };
    let settings = as_a_manager(&sams, &adas, zone);
    let adas_record = as_a_manager(&sams, &adas, away);
    server.storage.put_test_record(id(A), &settings);
    server.storage.put_test_record(id(A), &adas_record);
    // The list goes on without Sam's promotion, and says what he was then.
    assert_done(&change(&server, &ada(), &adas.cancel(OPEN)).await);

    for device in [ada(), sam()] {
        let look = look(&server, &device).await;

        let household = &look.opened.household;
        assert_ne!(time_zone_of(household), Some("Asia/Tokyo"));
        assert!(!look.member(ADA).away);
        // Sam's app wrote them as of a list in which he is a manager.
        let ignored = [
            (Slot::Household, Unread::OtherList(Some(id(SAM)))),
            (Slot::Member(id(ADA)), Unread::OtherList(Some(id(SAM)))),
        ];
        assert_eq!(household.ignored, ignored);
        // Nothing else is hidden.
        assert_eq!(look.name_of(KIM), Some("Kim"));
    }
}

#[tokio::test]
async fn a_member_invented_by_the_server_is_not_accepted() {
    let theirs = keys_of(A, UNKNOWN);
    let link = link_of(A, UNKNOWN);
    let invent = |entry: &mut Entry| {
        entry.change = RosterChange::Invite {
            invitation: id(UNKNOWN),
            to: None,
            public: link.public(),
            expires_at: now() + 3600,
        };
    };
    let server = only_a();
    let adas = look(&server, &ada()).await;
    let honest = Honest::new(&adas);
    let number = adas.opened.roster.number() + 1;
    // In the name of Ada, whose keys the server does not have.
    let invented = SignedEntry {
        signature: honest
            .entry(
                &Device {
                    secret: theirs,
                    ..ada()
                },
                invent,
            )
            .signature,
        ..honest.entry(&ada(), invent)
    };
    server
        .storage
        .put_test_entries(id(A), number, &[invented], now());

    let (status, _, body) = ask(&server, &ada(), Method::GET, HOUSEHOLD, b"").await;

    // The server hands it out, and no device believes the list any more.
    assert_eq!(status, StatusCode::OK);
    let given = Everything::from_bytes(&body).unwrap();
    assert_eq!(given.entries.len(), usize::try_from(number).unwrap());
    let refused = NotOpened::List(ListRefused::Broken);
    for device in [ada(), sam()] {
        assert_eq!(device.open(&given).unwrap_err(), refused);
    }

    // Or the server lets someone in with the lock of a key of its own.
    let mut given = adas.everything;
    given.locks = vec![(1, vec![1; keys::LOCK])];
    let own = Submitted::found(id(A), id(ADA), ada().secret, &mut devices::rng());
    given.locks.push((1, own.unwrap().2.locks[0].1.clone()));
    assert_eq!(ada().open(&given).unwrap_err(), NotOpened::NoKey);
}

/// Every text in a household that only its members may read.
const SECRETS: [&str; 10] = [
    "Adelheid",
    "Samson",
    "Kimberley",
    "Kunigunde",
    "Balthasar",
    "Leopoldine",
    "Europe/Paris",
    "Asia/Tokyo",
    "America/Lima",
    // The household itself, in all of its settings.
    "Rue des Lilas",
];

/// What signing in takes, as it is sent and as text.
fn secrets_of(sign_in: &SignIn, answer: &Answer) -> Vec<Vec<u8>> {
    assert_eq!(answer.0, StatusCode::OK);
    let cookie = answer.1[header::SET_COOKIE].to_str().unwrap();
    let (_name, token) = cookie.split_once(';').unwrap().0.split_once('=').unwrap();
    let digits = token.as_bytes().chunks(2);
    let digits = digits.map(|two| std::str::from_utf8(two).unwrap());
    let bytes: Vec<_> = digits
        .map(|two| u8::from_str_radix(two, 16).unwrap())
        .collect();
    assert_eq!(bytes.len(), 32);
    let proof = sign_in.proof.as_bytes();
    let hex: String = proof.iter().map(|byte| format!("{byte:02x}")).collect();
    vec![token.into(), bytes, proof.to_vec(), hex.into()]
}

/// Someone who types their password in the place of the name, or has no account.
const NO_ACCOUNT: &str = "correct-horse-battery-staple";

/// Signs in, after a failure, and gives what must be in no file and no log.
async fn signs_in(server: &Server, sent: &SignIn) -> Vec<Vec<u8>> {
    let sends = async |sent: &SignIn| {
        let asked = request(None, Method::POST, SESSION, &sent.to_bytes());
        send(&server.router, asked).await
    };
    for wrong in [
        devices::sign_in_as(NO_ACCOUNT, "nobody"),
        devices::sign_in_as("ada", "nobody"),
    ] {
        assert_eq!(sends(&wrong).await.0, StatusCode::UNAUTHORIZED);
        let user_name = wrong.user_name;
        let asked = AskWork { user_name }.to_bytes();
        let asked = request(None, Method::POST, WORK, &asked);
        assert_eq!(send(&server.router, asked).await.0, StatusCode::OK);
    }
    let answer = sends(sent).await;
    let mut secrets = secrets_of(sent, &answer);
    secrets.push(devices::proof_of("nobody").as_bytes().to_vec());
    secrets.push(NO_ACCOUNT.into());
    // The cookie is sent with each request.
    let mut asked = request(None, Method::GET, HOUSEHOLD, b"");
    let cookie = answer.1[header::SET_COOKIE].clone();
    asked.headers_mut().insert(header::COOKIE, cookie);
    assert_eq!(send(&server.router, asked).await.0, StatusCode::OK);
    secrets
}

#[test]
fn no_secret_is_in_the_data_folder_or_the_log() {
    let (log, _guard) = log::captured::start("trace,tower=trace,axum=trace,hyper=trace");
    // The threads that wait for the database log to the same place.
    let log_of_the_test = dispatcher::get_default(Clone::clone);
    let runtime = Builder::new_current_thread()
        .enable_time()
        .on_thread_start(move || {
            std::mem::forget(dispatcher::set_default(&log_of_the_test));
        })
        .build()
        .unwrap();

    let secrets = runtime.block_on(async {
        // Whoever signs in, with a real password on a new server too.
        let new = serve_new(devices::empty());
        let set_up = devices::DRAFT.message(devices::SETUP_CODE, &devices::device_of("ada"));
        let asked = request(None, Method::POST, SET_UP, &set_up.to_bytes());
        assert_eq!(send(&new.router, asked).await.0, StatusCode::NO_CONTENT);
        let sent = SignIn {
            proof: set_up.proof,
            ..devices::sign_in_as("ada", "")
        };
        let mut secrets = signs_in(&new, &sent).await;
        secrets.push(devices::PASSWORD.into());
        secrets.push(devices::SETUP_CODE.into());
        nothing_readable(&new, &secrets);

        let server = only_a();
        secrets.extend(signs_in(&server, &devices::sign_in_as("ada", "ada")).await);
        nothing_readable(&server, &secrets);

        let (ada, sam) = (ada(), sam());
        let writes = async |by: &Device, path: &str, make: &dyn Fn(&Look) -> SealedRecord| {
            let record = make(&look(&server, by).await);
            assert_done(&put(&server, by, path, &record).await);
            // One that is refused, twice.
            for _ in 0..2 {
                let stale = SealedRecord {
                    version: 90,
                    ..record.clone()
                };
                assert_eq!(put(&server, by, path, &stale).await.0, StatusCode::CONFLICT);
            }
            nothing_readable(&server, &[]);
        };
        let [
            adelheid,
            samson,
            kimberley,
            kunigunde,
            balthasar,
            leopoldine,
            paris,
            tokyo,
            lima,
            home,
        ] = SECRETS;
        writes(&ada, RECORD, &|look| look.time_zone(paris)).await;
        writes(&ada, RECORD, &|look| look.time_zone(tokyo)).await;
        writes(&ada, &record_of(ADA), &|look| look.name(ADA, adelheid)).await;
        writes(&sam, &record_of(SAM), &|look| look.name(SAM, samson)).await;
        writes(&ada, &record_of(KIM), &|look| look.name(KIM, kimberley)).await;
        writes(&ada, &record_of(KIM), &|look| look.name(KIM, kunigunde)).await;
        writes(&sam, &record_of(SAM), &|look| look.name(SAM, balthasar)).await;
        let adas = look(&server, &ada).await;
        assert_done(&change(&server, &ada, &adas.add(NEW, leopoldine)).await);
        let adas = look(&server, &ada).await;
        assert_done(&change(&server, &ada, &adas.remove(NEW)).await);
        nothing_readable(&server, &[]);
        let adas = look(&server, &ada).await;
        assert_done(&change(&server, &ada, &adas.forget(SAM)).await);
        nothing_readable(&server, &[]);
        writes(&ada, RECORD, &|look| look.time_zone(lima)).await;
        // They are really there, for Ada.
        let adas = look(&server, &ada).await;
        assert_eq!(adas.name_of(KIM), Some(kunigunde));
        assert_eq!(adas.name_of(NEW), Some(leopoldine));
        let settings = adas.opened.household.settings.unwrap();
        assert_eq!((&*settings.name, &*settings.time_zone), (home, lima));

        // And a failure, which is logged.
        server.storage.break_households();
        let failed = ask(&server, &ada, Method::GET, HOUSEHOLD, b"").await;
        assert_eq!(failed.0, StatusCode::SERVICE_UNAVAILABLE);
        secrets
    });

    let log = log.text();
    assert!(log.contains("/api/household/changes"), "{log}");
    assert!(log.contains("ERROR"), "{log}");
    assert!(log.contains("POST /api/session 401"), "{log}");
    for secret in SECRETS {
        assert!(!log.contains(secret), "{secret}: {log}");
    }
    for (number, secret) in secrets.iter().enumerate() {
        let there = devices::has(log.as_bytes(), secret);
        assert!(!there, "the secret {number} is in the log");
    }
    for named in [A, ADA, SAM, KIM, NEW, OPEN] {
        assert!(!log.contains(&id(named).to_string()), "{named:x}: {log}");
    }
}

/// No file of the data folder has any of `SECRETS`, or one of these.
fn nothing_readable(server: &Server, more: &[Vec<u8>]) {
    let named = SECRETS.iter().map(|secret| secret.as_bytes());
    for secret in named.chain(more.iter().map(|secret| &secret[..])) {
        let files = devices::files_with(server.folder.path(), &[secret]);
        let shown = String::from_utf8_lossy(secret);
        assert!(files.is_empty(), "{shown} in {files:?}");
    }
}

#[tokio::test]
async fn a_removed_member_opens_nothing_new() {
    let server = only_a();
    let known = look(&server, &sam()).await;
    let adas = look(&server, &ada()).await;
    assert_done(&change(&server, &ada(), &adas.remove(SAM)).await);
    let adas = look(&server, &ada()).await;
    let kims = adas.name(KIM, "Kunigunde");
    assert_done(&put(&server, &ada(), &record_of(KIM), &kims).await);
    assert_done(&put(&server, &ada(), RECORD, &adas.time_zone("Asia/Tokyo")).await);

    // Sam copies everything that the server has, and says that all locks are his.
    let mut copy = look(&server, &ada()).await.everything;
    let locks = server.storage.test_locks(id(A));
    let present = adas.opened.roster.key();
    let with = sam().secret.receiving();
    for (_, _, locked) in &locks {
        for holder in [ADA, SAM, OPEN] {
            let opened = HouseholdKey::unlock(id(A), id(holder), with, locked, present);
            assert!(opened.is_err());
        }
    }
    copy.locks = locks
        .into_iter()
        .map(|(_, number, locked)| (number, locked))
        .collect();
    assert_eq!(sam().open(&copy).unwrap_err(), NotOpened::NotAMember);

    // With the key that he had, he reads what he could before and nothing else.
    let keys = &known.opened.keys;
    let list = &adas.opened.roster;
    let shown = Household::open(
        list,
        keys,
        &copy.records,
        Given::Together,
        &mut Seen::default(),
    );
    let name = |of| {
        let mut members = shown.members.iter();
        let member = members.find(|one| one.id == id(of)).unwrap();
        member.profile.as_ref().map(|profile| profile.name.as_str())
    };
    assert_eq!((name(ADA), name(KIM)), (Some("Ada"), None));
    assert_eq!(shown.settings, None);
    let missing = Unread::MissingKey;
    let ignored = [(Slot::Household, missing), (Slot::Member(id(KIM)), missing)];
    assert_eq!(shown.ignored, ignored);
    // No older key leads to the new one.
    assert_eq!(copy.older.len(), 2);
}

#[tokio::test]
async fn a_removal_that_forgets_someone_is_refused() {
    let server = only_a();
    let adas = look(&server, &ada()).await;
    let right = adas.remove(KIM);
    let before = server.storage.everything_stored(None);
    assert_eq!(right.locks.len(), 3, "Ada, Sam and the link");

    let mut wrong: Vec<(String, Submitted)> = (0..3)
        .map(|left_out| {
            let mut submitted = right.clone();
            submitted.locks.remove(left_out);
            (format!("without lock {left_out}"), submitted)
        })
        .collect();
    for holder in [KIM, UNKNOWN, SAM] {
        let mut submitted = right.clone();
        submitted.locks.push((id(holder), vec![0; keys::LOCK]));
        wrong.push((format!("one more for {holder:x}"), submitted));
    }
    // The link comes last. By the list that the entry follows, the device knew it: so
    // it took it for expired, and its clock is wrong.
    let (_, without_the_link) = wrong.remove(2);
    let answer = change(&server, &ada(), &without_the_link).await;
    assert_refused(&answer, StatusCode::CONFLICT, "wrong_time", "the link");
    for (what, submitted) in wrong {
        let answer = change(&server, &ada(), &submitted).await;

        assert_refused(&answer, StatusCode::BAD_REQUEST, "bad_request", &what);
    }

    assert!(server.storage.everything_stored(None) == before);
    assert_done(&change(&server, &ada(), &right).await);
}

#[tokio::test]
async fn every_refusal_has_its_answer() {
    let server = only_a();
    let (ada, sam) = (ada(), sam());
    let adas = look(&server, &ada).await;
    let honest = Honest::new(&adas);
    let forbidden = (StatusCode::FORBIDDEN, "not_a_manager");
    let not_found = (StatusCode::NOT_FOUND, "not_found");
    let bad = (StatusCode::BAD_REQUEST, "bad_request");
    let conflict = |error| (StatusCode::CONFLICT, error);
    let with = |by: &Device, change| alone(honest.entry(by, |entry| entry.change = change));
    let role = |of, to| RosterChange::ChangeRole { of: id(of), to };
    let invite = |to| RosterChange::Invite {
        invitation: id(LINK),
        to: Some(id(to)),
        public: link_of(A, LINK).public(),
        expires_at: now() + 3600,
    };
    let remove = |of| RosterChange::Remove { of: id(of) };
    let public = ada.secret.public();
    let founding = RosterChange::Found {
        member: id(ADA),
        public: public.clone(),
    };
    let joining = |invitation| RosterChange::Join {
        invitation: id(invitation),
        member: id(ADA),
        public: public.clone(),
    };
    let mut newer = adas.role(SAM, Role::Manager);
    newer.entry.entry[0] = 2;
    let early = alone(honest.entry(&ada, |entry| entry.number += 1));
    let late = alone(honest.entry(&ada, |entry| entry.number -= 1));
    let elsewhere = alone(honest.entry(&ada, |entry| entry.previous = [9; 32]));
    let mut unsigned = adas.role(SAM, Role::Manager);
    unsigned.entry.signature = adas.cancel(OPEN).entry.signature;
    let before = server.storage.everything_stored(None);

    for (what, who, submitted, (status, error)) in [
        ("no right", &sam, with(&sam, remove(ADA)), forbidden),
        (
            "no right, for nobody",
            &sam,
            with(&sam, remove(UNKNOWN)),
            forbidden,
        ),
        ("a stranger", &ada, with(&ada, remove(UNKNOWN)), not_found),
        (
            "the last manager",
            &ada,
            with(&ada, remove(ADA)),
            conflict("last_manager"),
        ),
        (
            "the last manager's role",
            &ada,
            with(&ada, role(ADA, Role::Member)),
            conflict("last_manager"),
        ),
        (
            "no login",
            &ada,
            with(&ada, role(KIM, Role::Manager)),
            conflict("no_login"),
        ),
        (
            "a login already",
            &ada,
            with(&ada, invite(SAM)),
            conflict("has_login"),
        ),
        ("too early", &ada, early, conflict("out_of_date")),
        ("too late", &ada, late, conflict("out_of_date")),
        ("after another", &ada, elsewhere, conflict("out_of_date")),
        ("a newer kind", &ada, newer, conflict("too_new")),
        ("a false signature", &ada, unsigned, bad),
        ("founding", &ada, with(&ada, founding), bad),
        ("joining", &ada, with(&ada, joining(OPEN)), bad),
        (
            "joining without a link",
            &ada,
            with(&ada, joining(UNKNOWN)),
            bad,
        ),
        ("sent by another", &sam, adas.role(SAM, Role::Manager), bad),
    ] {
        let answer = change(&server, who, &submitted).await;

        assert_refused(&answer, status, error, what);
    }
    assert!(server.storage.everything_stored(None) == before);
}

#[tokio::test]
async fn a_body_that_cannot_be_read_is_refused_alike() {
    let server = only_a();
    let adas = look(&server, &ada()).await;
    let before = server.storage.everything_stored(None);
    let bodies = [
        (
            CHANGES.to_owned(),
            Method::POST,
            adas.role(SAM, Role::Manager).to_bytes(),
        ),
        (
            RECORD.to_owned(),
            Method::PUT,
            adas.time_zone("Asia/Tokyo").to_bytes(),
        ),
        (record_of(KIM), Method::PUT, adas.away(KIM, true).to_bytes()),
        (OLDER_KEYS.to_owned(), Method::POST, mended().to_bytes()),
        (PASSWORD_LOCK.to_owned(), Method::PUT, new_lock().to_bytes()),
        (
            record_of(UNKNOWN),
            Method::PUT,
            adas.away(KIM, true).to_bytes(),
        ),
    ];
    // To every caller alike, whatever the address names.
    for who in [ada(), sam()] {
        for (path, method, body) in &bodies {
            let bad = async |body: &[u8]| ask(&server, &who, method.clone(), path, body).await;
            for broken in [
                &[][..],
                &body[..body.len() - 1],
                &[body, &[0][..]].concat(),
                &[&[0], &body[1..]].concat(),
            ] {
                let answer = bad(broken).await;
                assert_refused(&answer, StatusCode::BAD_REQUEST, "bad_request", path);
            }
            let newer = bad(&[&[2], &body[1..]].concat()).await;
            assert_refused(&newer, StatusCode::CONFLICT, "too_new", path);
            let small = path == PASSWORD_LOCK;
            let limit = if small { SMALL_BODY } else { MOST_BODY };
            let most = bad(&vec![0; limit]).await;
            assert_refused(&most, StatusCode::BAD_REQUEST, "bad_request", path);
            let more = bad(&vec![0; limit + 1]).await;
            assert_refused(&more, StatusCode::PAYLOAD_TOO_LARGE, "too_large", path);
        }
    }
    assert!(server.storage.everything_stored(None) == before);
}

/// What a request says of the page that it comes from, and whether that is ours.
const PAGES: &[(&[(&str, &str)], bool)] = &[
    (&[(SITE, "same-origin")], true),
    (&[(SITE, "same-site")], false),
    (&[(SITE, "cross-site")], false),
    // An address that someone typed: never a change.
    (&[(SITE, "none")], false),
    (&[(SITE, "")], false),
    (&[(SITE, "same-origin, cross-site")], false),
    (&[(SITE, "same-origin"), (SITE, "cross-site")], false),
    // Where it is given, it counts alone.
    (
        &[
            (SITE, "cross-site"),
            ("origin", "https://chores.example"),
            ("host", "chores.example"),
        ],
        false,
    ),
    // A browser leaves it out over plain HTTP in a home network.
    (
        &[
            ("origin", "http://192.168.1.10:8080"),
            ("host", "192.168.1.10:8080"),
        ],
        true,
    ),
    (
        &[
            ("origin", "https://chores.example"),
            ("host", "Chores.Example"),
        ],
        true,
    ),
    (
        &[("origin", "http://[::1]:8080"), ("host", "[::1]:8080")],
        true,
    ),
    (
        &[
            ("origin", "http://192.168.1.10:8081"),
            ("host", "192.168.1.10:8080"),
        ],
        false,
    ),
    (
        &[
            ("origin", "https://evil.example"),
            ("host", "chores.example"),
        ],
        false,
    ),
    (
        &[
            ("origin", "https://chores.example.evil.example"),
            ("host", "chores.example"),
        ],
        false,
    ),
    (
        &[
            ("origin", "https://chores.example"),
            ("origin", "https://evil.example"),
            ("host", "chores.example"),
        ],
        false,
    ),
    // Some proxies name the port that everybody leaves out.
    (
        &[
            ("origin", "https://chores.example"),
            ("host", "chores.example:443"),
        ],
        true,
    ),
    (
        &[
            ("origin", "http://192.168.1.10"),
            ("host", "192.168.1.10:80"),
        ],
        true,
    ),
    (&[("origin", "http://[::1]"), ("host", "[::1]:80")], true),
    (
        &[
            ("origin", "https://chores.example"),
            ("host", "chores.example:80"),
        ],
        false,
    ),
    (
        &[
            ("origin", "http://chores.example"),
            ("host", "chores.example:443"),
        ],
        false,
    ),
    (
        &[
            ("origin", "https://chores.example"),
            ("host", "chores.example:4430"),
        ],
        false,
    ),
    (
        &[
            ("origin", "https://chores.example:8443"),
            ("host", "chores.example:443"),
        ],
        false,
    ),
    (&[("origin", "null"), ("host", "null")], false),
    (
        &[("origin", "chores.example"), ("host", "chores.example")],
        false,
    ),
    (&[("origin", "https://"), ("host", "")], false),
    (&[("origin", "https://chores.example")], false),
    (&[("host", "chores.example")], false),
    // Programs.
    (&[], false),
];

#[tokio::test]
async fn a_request_from_another_site_is_refused() {
    let methods = [
        Method::POST,
        Method::PUT,
        Method::DELETE,
        Method::PATCH,
        Method::OPTIONS,
    ];
    let open = OPEN_ADDRESSES.iter().map(|address| address.path);
    let known = ADDRESSES.iter().map(|address| address.path).chain(open);
    let others = ["/api/health", "/api/about", "/api", "/api/nothing"];
    let server = server();
    for path in known.chain(others) {
        let path = filled(path, &id(SAM).to_string());
        for (headers, ours) in PAGES {
            for method in &methods {
                let noted = Arc::new(AtomicBool::new(false));
                let mut asked = request(Some(&ada()), method.clone(), &path, b"");
                *asked.body_mut() = Body::new(Watched(noted.clone()));
                asked.headers_mut().remove(SITE);
                for (name, value) in *headers {
                    asked.headers_mut().append(*name, value.parse().unwrap());
                }

                let answer = send(&server.router, asked).await;

                let asked = format!("{method} {path} {headers:?}");
                if *ours {
                    assert_ne!(answer.0, StatusCode::FORBIDDEN, "{asked}");
                } else {
                    assert_refused(&answer, StatusCode::FORBIDDEN, "wrong_origin", &asked);
                    assert!(!noted.load(Ordering::Relaxed), "{asked}");
                }
            }
        }
    }
}

/// A link to the app, and programs that watch it, change nothing.
#[tokio::test]
async fn a_request_that_only_reads_may_come_from_anywhere() {
    let server = server();
    for path in ["/api/health", "/api/about", HOUSEHOLD] {
        for method in [Method::GET, Method::HEAD] {
            let mut asked = request(Some(&ada()), method, path, b"");
            asked
                .headers_mut()
                .insert(SITE, "cross-site".parse().unwrap());

            assert_eq!(
                send(&server.router, asked).await.0,
                StatusCode::OK,
                "{path}"
            );
        }
    }
}

/// Nobody must become impossible to remove because the household is large, or because
/// someone spoilt many keys.
#[tokio::test]
async fn a_removal_for_200_holders_with_50_older_keys_fits_into_a_body() {
    let adas = look(&only_a(), &ada()).await;
    for mut largest in [adas.remove(SAM), adas.renew(new_keys_of(A, ADA))] {
        let lock = largest.locks[0].clone();
        largest.locks = vec![lock; 200];
        // Numbers take the most bytes when they are large.
        largest.older[0].number = u32::MAX;
        largest.older[0].sealed_with = u32::MAX;
        largest.older = vec![largest.older[0].clone(); 50];

        assert!(largest.to_bytes().len() <= MOST_BODY);
    }
}

#[test]
fn a_limit_has_an_answer_of_its_own() {
    for (denied, status, error) in [
        (Denied::TooMany, StatusCode::TOO_MANY_REQUESTS, "too_many"),
        (Denied::Full, StatusCode::CONFLICT, "household_full"),
        (
            ListRefused::Full.into(),
            StatusCode::CONFLICT,
            "household_full",
        ),
        (
            ListRefused::WrongTime.into(),
            StatusCode::CONFLICT,
            "wrong_time",
        ),
    ] {
        let answer = Refused::from(denied).answer();
        assert_eq!(answer.status(), status, "{error}");
        let (answer, body) = answer.into_parts();
        assert_eq!(answer.headers[header::CONTENT_TYPE], "application/json");
        let body = Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(to_bytes(body, 100));
        assert_eq!(body.unwrap(), format!(r#"{{"error":"{error}"}}"#));
    }
}

#[tokio::test]
async fn an_address_goes_by_the_clock_that_it_is_given() {
    // Not so long that nobody is signed in any more.
    let a_month_ahead = || stopped() + 30 * 24 * 3600;
    let server = serve_at(devices::only_a(), a_month_ahead);
    let adas = look(&server, &ada()).await;

    let answer = change(&server, &ada(), &adas.invite(LINK, None)).await;

    assert_refused(&answer, StatusCode::CONFLICT, "wrong_time", "invite");
}

#[tokio::test]
async fn a_body_has_to_say_that_it_is_bytes() {
    for (kind, status) in [
        (None, StatusCode::BAD_REQUEST),
        // What a form of another site can send.
        (Some("text/plain"), StatusCode::BAD_REQUEST),
        (
            Some("application/x-www-form-urlencoded"),
            StatusCode::BAD_REQUEST,
        ),
        (Some("application/json"), StatusCode::BAD_REQUEST),
        (Some("application/octet-streams"), StatusCode::BAD_REQUEST),
        (Some("Application/Octet-Stream"), StatusCode::NO_CONTENT),
    ] {
        let server = only_a();
        let adas = look(&server, &ada()).await;
        for (path, method, body) in [
            (
                CHANGES,
                Method::POST,
                adas.role(SAM, Role::Manager).to_bytes(),
            ),
            (RECORD, Method::PUT, adas.time_zone("Asia/Tokyo").to_bytes()),
            (OLDER_KEYS, Method::POST, mended().to_bytes()),
            (PASSWORD_LOCK, Method::PUT, new_lock().to_bytes()),
            (
                &record_of(KIM),
                Method::PUT,
                adas.away(KIM, true).to_bytes(),
            ),
        ] {
            let mut asked = request(Some(&ada()), method, path, &body);
            asked.headers_mut().remove(header::CONTENT_TYPE);
            if let Some(kind) = kind {
                let kind = kind.parse().unwrap();
                asked.headers_mut().insert(header::CONTENT_TYPE, kind);
            }

            let answer = send(&server.router, asked).await;

            assert_eq!(answer.0, status, "{kind:?} {path}");
        }
    }
}

#[tokio::test]
async fn a_method_that_an_address_does_not_have_is_refused() {
    let server = server();
    for address in ADDRESSES {
        let path = filled(address.path, &id(SAM).to_string());

        let answer = ask(&server, &ada(), Method::PATCH, &path, b"").await;

        assert_eq!(answer.0, StatusCode::METHOD_NOT_ALLOWED, "{path}");
        assert_eq!(answer.1["x-content-type-options"], "nosniff", "{path}");
    }
}

#[tokio::test]
async fn a_database_that_fails_is_unavailable_and_said_once() {
    let server = server();
    let removal = look(&server, &ada()).await.remove(SAM);
    server.storage.break_households();
    let (log, _guard) = log::captured::start("info");

    let answer = change(&server, &ada(), &removal).await;

    let unavailable = StatusCode::SERVICE_UNAVAILABLE;
    assert_refused(&answer, unavailable, "unavailable", "broken");
    let log = log.text();
    let errors: Vec<_> = log.lines().filter(|line| line.contains("ERROR")).collect();
    assert_eq!(errors.len(), 1, "{log}");
    assert!(errors[0].contains("Unknown"), "{log}");
    // Neither what was asked nor what the database says.
    for hidden in [&id(A).to_string(), &id(SAM).to_string(), "roster", "gone"] {
        assert!(!log.contains(hidden), "{log}");
    }
}

#[tokio::test]
async fn a_damaged_list_is_unavailable_and_said_once() {
    let server = server();
    let adas = look(&server, &ada()).await;
    // The first entry once more.
    let number = adas.opened.roster.number() + 1;
    let first = &adas.everything.entries[0];
    server
        .storage
        .put_test_entries(id(A), number, std::slice::from_ref(first), now());
    let (log, _guard) = log::captured::start("info");

    let answer = ask(&server, &ada(), Method::GET, HOUSEHOLD, b"").await;

    let unavailable = StatusCode::SERVICE_UNAVAILABLE;
    assert_refused(&answer, unavailable, "unavailable", "damaged");
    let log = log.text();
    let errors: Vec<_> = log.lines().filter(|line| line.contains("ERROR")).collect();
    assert_eq!(errors.len(), 1, "{log}");
    assert!(errors[0].contains("list of members"), "{log}");
    assert!(!log.contains(&id(A).to_string()), "{log}");
}

/// Knows Ada without asking the database.
fn always_ada(_: &Storage, _: &HeaderMap, _: i64) -> Result<Option<Caller>, Denied> {
    Ok(Some(ada().caller()))
}

#[test]
fn a_database_that_makes_wait_does_not_hold_up_other_requests() {
    let runtime = Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    // The first waits to learn who asks, the second for what is asked.
    for identify in [sessions::identify as Identify, always_ada] {
        let server = server();
        let storage = server.storage.clone();
        let router = web::router_with(
            storage,
            |_| None,
            "https://example.org/",
            identify,
            stopped,
            FirstStart::default(),
        );

        let busy = server.storage.hold_database();
        let member = router.clone();
        let waiting = runtime.spawn(async move {
            let asked = request(Some(&ada()), Method::GET, HOUSEHOLD, b"");
            send(&member, asked).await.0
        });
        // Time for the request to reach the database.
        thread::sleep(Duration::from_millis(200));
        let (answered, about) = mpsc::channel();
        runtime.spawn(async move {
            let asked = request(None, Method::GET, "/api/about", b"");
            answered.send(send(&router, asked).await.0)
        });
        // The limit is only reached when the test fails.
        let about = about.recv_timeout(Duration::from_secs(5));
        drop(busy);

        assert_eq!(about, Ok(StatusCode::OK));
        assert_eq!(runtime.block_on(waiting).unwrap(), StatusCode::OK);
    }
}

/// A body that notes whether it was asked for anything.
struct Watched(Arc<AtomicBool>);

impl HttpBody for Watched {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        self.0.store(true, Ordering::Relaxed);
        Poll::Ready(None)
    }
}

#[tokio::test]
async fn the_body_is_not_read_before_the_caller_is_known() {
    let server = server();
    for address in ADDRESSES {
        let path = filled(address.path, &id(SAM).to_string());
        // With a caller it is read, so the note can be trusted.
        for (who, read) in [(None, false), (Some(ada()), true)] {
            let noted = Arc::new(AtomicBool::new(false));
            let mut asked = request(who.as_ref(), method_of(address), &path, b"");
            *asked.body_mut() = Body::new(Watched(noted.clone()));

            let answer = send(&server.router, asked).await;

            assert_eq!(noted.load(Ordering::Relaxed), read, "{path}");
            assert_eq!(answer.0 == StatusCode::UNAUTHORIZED, !read, "{path}");
        }
    }
}

#[tokio::test]
async fn a_handler_that_crashes_is_answered_as_elsewhere() {
    fn crash(_: &Storage, _: &Caller, _: &Asked) -> Result<Response, Refused> {
        panic!("a crash for the test")
    }
    let server = server();
    let shared = Arc::new(super::Server {
        storage: server.storage.clone(),
        identify: sessions::identify,
        clock: stopped,
        attempts: Attempts::default(),
        first_start: FirstStart::default(),
    });
    let route = move |params: Params, request: axum::extract::Request| {
        answer(a_member_asks(shared.clone(), crash, params, request))
    };
    let router = log::requests(Router::new().route("/crash", get(route)));

    let asked = request(Some(&ada()), Method::GET, "/crash", b"");
    let (status, _, body) = send(&router, asked).await;

    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body, br#"{"error":"internal"}"#);
}
