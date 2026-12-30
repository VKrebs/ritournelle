//! The addresses for members of a household and those for everyone, and their answers.

use std::panic;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::extract::rejection::RawPathParamsRejection;
use axum::extract::{DefaultBodyLimit, FromRequest, RawPathParams, Request};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodFilter, on};
use ritournelle_core::record::{SealedRecord, Slot};
use ritournelle_core::roster;
use ritournelle_core::wire::{Mended, Message, Submitted};
use ritournelle_core::{Id, Refusal};
use serde_json::json;
use tracing::error;

use crate::first_start::{self, FirstStart};
use crate::sign_in::{self, Attempts, Wait};
use crate::storage::households::{self, Caller, Denied};
use crate::storage::{Clock, Storage};
use crate::{sessions, web};

/// Says who sends a request with these headers at this time. Nobody is no error, and a
/// database that does not answer is not nobody: a device forgets its keys when it hears
/// that it is not signed in.
pub type Identify = fn(&Storage, &HeaderMap, i64) -> Result<Option<Caller>, Denied>;

/// The most that a body of a member takes. The longest is a change that brings a new
/// household key, with a lock of about 1.2 kB for each member with a login and each open
/// invitation, of which `core` allows 200, and with older keys of 80 bytes: room for
/// more than 50 of them beside that.
const MOST_BODY: usize = 256 * 1024;

/// The most for addresses that take a name, a proof or a lock. The longest is a sign-in,
/// with less than 600 bytes.
const SMALL_BODY: usize = 1024;

/// The most for a new household: its founding with about 8 kB, and two records of 8 KiB
/// each, as the first ones hold little.
const SET_UP_BODY: usize = 32 * 1024;

/// How long a body may take to arrive: a short one of someone whom the server does not
/// know, and a longer one of a member, whose phone may have a bad connection.
const BODY_OF_ANYONE: Duration = Duration::from_secs(10);
const BODY_OF_A_MEMBER: Duration = Duration::from_secs(60);

/// The type of what `wire` writes.
const BYTES: &str = "application/octet-stream";

/// What the addresses work with, for as long as the server runs.
pub struct Server {
    pub storage: Arc<Storage>,
    pub identify: Identify,
    clock: Clock,
    pub attempts: Attempts,
    pub first_start: FirstStart,
}

/// What a request asks.
pub struct Asked {
    /// What the placeholder of the path names.
    named: Id,
    pub headers: HeaderMap,
    body: Bytes,
    /// When it came.
    pub now: i64,
}

/// Answers a member at one address. It may wait for the database.
type Handler = fn(&Storage, &Caller, &Asked) -> Result<Response, Refused>;

/// The same for anyone.
type OpenHandler = fn(&Server, &Asked) -> Result<Response, Refused>;

/// A method and path, and what answers there.
pub struct Address<H> {
    pub method: MethodFilter,
    /// With one `{placeholder}` at most.
    pub path: &'static str,
    /// The most bytes of a body.
    most: usize,
    handler: H,
}

const fn address<H: Copy>(
    method: MethodFilter,
    path: &'static str,
    most: usize,
    handler: H,
) -> Address<H> {
    Address {
        method,
        path,
        most,
        handler,
    }
}

/// Every address for members. A route for a member is made here and nowhere
/// else, so that the isolation test sees it.
pub const ADDRESSES: &[Address<Handler>] = &[
    address(MethodFilter::GET, "/api/household", MOST_BODY, household),
    address(
        MethodFilter::POST,
        "/api/household/changes",
        MOST_BODY,
        change,
    ),
    address(
        MethodFilter::POST,
        "/api/household/older-keys",
        MOST_BODY,
        older_keys,
    ),
    address(
        MethodFilter::PUT,
        "/api/household/record",
        MOST_BODY,
        household_record,
    ),
    address(
        MethodFilter::PUT,
        "/api/members/{member}/record",
        MOST_BODY,
        member_record,
    ),
    address(
        MethodFilter::PUT,
        "/api/account/password-lock",
        SMALL_BODY,
        password_lock,
    ),
    address(MethodFilter::DELETE, "/api/session", SMALL_BODY, sign_out),
];

/// Every address that answers anyone, besides those of `web.rs`, which say the same to
/// all. Whatever stands here is open to the whole internet: it takes little, does little,
/// and tells nothing of who is here.
pub const OPEN_ADDRESSES: &[Address<OpenHandler>] = &[
    address(
        MethodFilter::GET,
        "/api/session",
        SMALL_BODY,
        sessions::state,
    ),
    address(
        MethodFilter::POST,
        "/api/session",
        SMALL_BODY,
        sign_in::sign_in,
    ),
    address(
        MethodFilter::POST,
        "/api/session/work",
        SMALL_BODY,
        sign_in::work,
    ),
    address(
        MethodFilter::POST,
        "/api/setup/code",
        SMALL_BODY,
        first_start::check_code,
    ),
    address(
        MethodFilter::POST,
        "/api/setup",
        SET_UP_BODY,
        first_start::set_up,
    ),
];

/// The routes of `ADDRESSES` and `OPEN_ADDRESSES`.
pub fn routes<S: Clone + Send + Sync + 'static>(
    storage: Arc<Storage>,
    identify: Identify,
    clock: Clock,
    first_start: FirstStart,
) -> Router<S> {
    let server = Arc::new(Server {
        storage,
        identify,
        clock,
        attempts: Attempts::default(),
        first_start,
    });
    let mut router = Router::new();
    for address in ADDRESSES {
        let (server, handler) = (server.clone(), address.handler);
        let route = move |params: Params, request: Request| {
            answer(a_member_asks(server.clone(), handler, params, request))
        };
        let limit = DefaultBodyLimit::max(address.most);
        router = router.route(address.path, on(address.method, route).route_layer(limit));
    }
    for address in OPEN_ADDRESSES {
        let (server, handler) = (server.clone(), address.handler);
        let route = move |request: Request| answer(anyone_asks(server.clone(), handler, request));
        let limit = DefaultBodyLimit::max(address.most);
        router = router.route(address.path, on(address.method, route).route_layer(limit));
    }
    router
}

type Params = Result<RawPathParams, RawPathParamsRejection>;

async fn answer(asks: impl Future<Output = Result<Response, Refused>>) -> Response {
    let mut response = asks.await.unwrap_or_else(Refused::answer);
    // What is said to one person is kept by nothing on the way.
    let never = HeaderValue::from_static("no-store");
    response.headers_mut().insert(header::CACHE_CONTROL, never);
    response
}

/// The caller first: who is not signed in learns nothing about the rest, and their body
/// is not read.
async fn a_member_asks(
    server: Arc<Server>,
    handler: Handler,
    params: Params,
    request: Request,
) -> Result<Response, Refused> {
    let headers = request.headers().clone();
    let (known, sent) = (server.clone(), headers.clone());
    let identified = move || (known.identify)(&known.storage, &sent, (known.clock)());
    let caller = waiting(identified).await??.ok_or(Denied::NotSignedIn)?;
    let asks = async {
        let asked = Asked {
            named: named(params),
            headers: headers.clone(),
            body: body_of(request, BODY_OF_A_MEMBER).await?,
            now: (server.clock)(),
        };
        waiting(move || handler(&server.storage, &caller, &asked)).await?
    };
    let response = asks.await.unwrap_or_else(Refused::answer);
    Ok(sessions::renew_cookie(response, &headers, &caller))
}

/// Nothing is known of who asks, so the body comes first: it is short, and the database
/// is not asked before all of it is there.
async fn anyone_asks(
    server: Arc<Server>,
    handler: OpenHandler,
    request: Request,
) -> Result<Response, Refused> {
    let headers = request.headers().clone();
    let asked = Asked {
        named: nobody(),
        headers,
        body: body_of(request, BODY_OF_ANYONE).await?,
        now: (server.clock)(),
    };
    waiting(move || handler(&server, &asked)).await?
}

async fn body_of(request: Request, within: Duration) -> Result<Bytes, Refused> {
    let body = tokio::time::timeout(within, Bytes::from_request(request, &()));
    let body = body.await.map_err(|_| Refused::TooSlow)?;
    body.map_err(|rejection| match rejection.status() {
        StatusCode::PAYLOAD_TOO_LARGE => Refused::TooLarge,
        _ => Refused::BadRequest,
    })
}

/// Off the threads that answer requests, since the database may make it wait.
async fn waiting<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, Refused> {
    tokio::task::spawn_blocking(work).await.map_err(|error| {
        match error.try_into_panic() {
            // Carried on, so that a crash is answered here as everywhere else.
            Ok(crash) => panic::resume_unwind(crash),
            // Never started: the server is stopping.
            Err(_) => Refused::Unavailable,
        }
    })
}

/// The identifier in the path. A badly written one becomes one that nothing
/// has, as identifiers are random: it is then answered like any unknown one,
/// after the same questions about the caller.
fn named(params: Params) -> Id {
    params
        .ok()
        .and_then(|params| params.iter().next().and_then(|(_, text)| text.parse().ok()))
        .unwrap_or_else(nobody)
}

/// What names nobody and nothing.
fn nobody() -> Id {
    Id::from_bytes([0; 16])
}

/// Why a request got nothing.
pub enum Refused {
    BadRequest,
    TooLarge,
    TooSlow,
    /// This is not the setup code.
    WrongCode,
    /// So many seconds until this user name can be tried again.
    Wait(i64),
    Unavailable,
    Denied(Denied),
}

impl From<roster::Refused> for Refused {
    fn from(refused: roster::Refused) -> Self {
        Self::Denied(refused.into())
    }
}

impl From<Wait> for Refused {
    fn from(Wait(seconds): Wait) -> Self {
        Self::Wait(seconds)
    }
}

impl From<Denied> for Refused {
    fn from(denied: Denied) -> Self {
        Self::Denied(denied)
    }
}

impl Refused {
    fn answer(self) -> Response {
        let (status, error) = match self {
            Self::BadRequest => (StatusCode::BAD_REQUEST, "bad_request"),
            Self::TooLarge => (StatusCode::PAYLOAD_TOO_LARGE, "too_large"),
            Self::TooSlow => (StatusCode::REQUEST_TIMEOUT, "too_slow"),
            Self::WrongCode => (StatusCode::FORBIDDEN, "wrong_code"),
            Self::Wait(seconds) => {
                let answer = web::json(StatusCode::TOO_MANY_REQUESTS, r#"{"error":"wait"}"#);
                return ([(header::RETRY_AFTER, seconds.to_string())], answer).into_response();
            }
            Self::Unavailable => unavailable(),
            Self::Denied(Denied::NotSignedIn) => (StatusCode::UNAUTHORIZED, "not_signed_in"),
            // Not the same as above: a device that hears that one forgets its keys.
            Self::Denied(Denied::WrongNameOrPassword) => {
                (StatusCode::UNAUTHORIZED, "wrong_name_or_password")
            }
            Self::Denied(Denied::AlreadySetUp) => (StatusCode::CONFLICT, "already_set_up"),
            Self::Denied(Denied::NotFound) => not_found(),
            Self::Denied(Denied::Broken) => (StatusCode::BAD_REQUEST, "bad_request"),
            Self::Denied(Denied::OutOfDate) => (StatusCode::CONFLICT, "out_of_date"),
            // The app is newer than this server, and says that the server needs an
            // upgrade.
            Self::Denied(Denied::TooNew) => (StatusCode::CONFLICT, "too_new"),
            Self::Denied(Denied::TooMany) => (StatusCode::TOO_MANY_REQUESTS, "too_many"),
            // Another day does not help: somebody has to go, or an invitation.
            Self::Denied(Denied::Full) => (StatusCode::CONFLICT, "household_full"),
            Self::Denied(Denied::WrongTime) => (StatusCode::CONFLICT, "wrong_time"),
            Self::Denied(Denied::Refused(refusal)) => match refusal {
                Refusal::NotAManager => (StatusCode::FORBIDDEN, "not_a_manager"),
                Refusal::LastManager => (StatusCode::CONFLICT, "last_manager"),
                Refusal::NoLogin => (StatusCode::CONFLICT, "no_login"),
                Refusal::HasLogin => (StatusCode::CONFLICT, "has_login"),
                Refusal::NotAMember | Refusal::UnknownMember => not_found(),
            },
            Self::Denied(Denied::BadList) => {
                error!(
                    "The stored list of members of a household is damaged. Restore the data \
                     from a backup."
                );
                unavailable()
            }
            Self::Denied(Denied::Failed(failure)) => {
                // Only the kind of the failure: its message may hold data.
                let kind = households::kind_of(&failure);
                error!(
                    "Could not read or change the data ({kind:?}). Check the free disk space \
                     and the permissions of the data folder."
                );
                unavailable()
            }
        };
        web::json(status, json!({ "error": error }).to_string())
    }
}

fn not_found() -> (StatusCode, &'static str) {
    (StatusCode::NOT_FOUND, "not_found")
}

fn unavailable() -> (StatusCode, &'static str) {
    (StatusCode::SERVICE_UNAVAILABLE, "unavailable")
}

/// All that the device of the caller needs.
fn household(storage: &Storage, caller: &Caller, _: &Asked) -> Result<Response, Refused> {
    let everything = storage.everything(caller)?;
    Ok(message(&everything))
}

/// A signed change of the list of members, with what comes with it.
fn change(storage: &Storage, caller: &Caller, asked: &Asked) -> Result<Response, Refused> {
    let submitted: Submitted = read(asked)?;
    storage.change(caller, &submitted, asked.now)?;
    Ok(done())
}

/// Older household keys, sealed again by a device that can.
fn older_keys(storage: &Storage, caller: &Caller, asked: &Asked) -> Result<Response, Refused> {
    let mended: Mended = read(asked)?;
    storage.mend(caller, &mended)?;
    Ok(done())
}

fn household_record(
    storage: &Storage,
    caller: &Caller,
    asked: &Asked,
) -> Result<Response, Refused> {
    write_record(storage, caller, asked, Slot::Household)
}

fn member_record(storage: &Storage, caller: &Caller, asked: &Asked) -> Result<Response, Refused> {
    write_record(storage, caller, asked, Slot::Member(asked.named))
}

/// The keys of the caller, locked again with the same password. The server cannot tell
/// whether they are the same.
fn password_lock(storage: &Storage, caller: &Caller, asked: &Asked) -> Result<Response, Refused> {
    storage.replace_password_lock(caller, &read(asked)?)?;
    Ok(done())
}

fn sign_out(storage: &Storage, caller: &Caller, _: &Asked) -> Result<Response, Refused> {
    storage.end_session(caller)?;
    Ok(([(header::SET_COOKIE, sessions::no_cookie())], done()).into_response())
}

/// Takes the record that the path names, and no other.
fn write_record(
    storage: &Storage,
    caller: &Caller,
    asked: &Asked,
    slot: Slot,
) -> Result<Response, Refused> {
    let record: SealedRecord = read(asked)?;
    if record.slot != slot {
        return Err(Refused::BadRequest);
    }
    storage.write_record(caller, &record)?;
    Ok(done())
}

/// The bytes of a message.
pub fn message(message: &impl Message) -> Response {
    ([(header::CONTENT_TYPE, BYTES)], message.to_bytes()).into_response()
}

/// What a body holds. Only its form is checked.
pub fn read<T: Message>(asked: &Asked) -> Result<T, Refused> {
    // A form of another site cannot send this type without being allowed to.
    let kind = asked.headers.get(header::CONTENT_TYPE);
    if !kind.is_some_and(|kind| kind.as_bytes().eq_ignore_ascii_case(BYTES.as_bytes())) {
        return Err(Refused::BadRequest);
    }
    Ok(T::from_bytes(&asked.body)?)
}

pub fn done() -> Response {
    StatusCode::NO_CONTENT.into_response()
}

#[cfg(test)]
pub mod tests;
