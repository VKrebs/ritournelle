//! The addresses for members of a household, and their answers.

use std::panic;
use std::sync::Arc;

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

use crate::storage::households::{self, Caller, Denied};
use crate::storage::{Clock, Storage};
use crate::web;

/// Says who sends a request with these headers, or that nobody is signed in.
pub type Identify = fn(&Storage, &HeaderMap) -> Option<Caller>;

/// Until there are sessions, nobody is signed in.
pub fn nobody(_: &Storage, _: &HeaderMap) -> Option<Caller> {
    None
}

/// The most that a body takes. The longest is a change that brings a new household
/// key, with a lock of about 1.2 kB for each member with a login and each open
/// invitation, of which `core` allows 200, and with older keys of 80 bytes: room for
/// more than 50 of them beside that.
const MOST_BODY: usize = 256 * 1024;

/// The type of what `wire` writes.
const BYTES: &str = "application/octet-stream";

/// What a request asks, once its caller is known.
struct Asked {
    /// What the placeholder of the path names.
    named: Id,
    headers: HeaderMap,
    body: Bytes,
    /// When it came.
    now: i64,
}

/// Answers one address. It may wait for the database.
type Handler = fn(&Storage, &Caller, &Asked) -> Result<Response, Refused>;

/// A method and path that needs a member.
pub struct Address {
    pub method: MethodFilter,
    /// With one `{placeholder}` at most.
    pub path: &'static str,
    handler: Handler,
}

const fn address(method: MethodFilter, path: &'static str, handler: Handler) -> Address {
    Address {
        method,
        path,
        handler,
    }
}

/// Every address for members. A route for a member is made here and nowhere
/// else, so that the isolation test sees it.
pub const ADDRESSES: &[Address] = &[
    address(MethodFilter::GET, "/api/household", household),
    address(MethodFilter::POST, "/api/household/changes", change),
    address(MethodFilter::POST, "/api/household/older-keys", older_keys),
    address(MethodFilter::PUT, "/api/household/record", household_record),
    address(
        MethodFilter::PUT,
        "/api/members/{member}/record",
        member_record,
    ),
];

/// The routes of `ADDRESSES`.
pub fn routes<S: Clone + Send + Sync + 'static>(
    storage: Arc<Storage>,
    identify: Identify,
    clock: Clock,
) -> Router<S> {
    ADDRESSES
        .iter()
        .fold(Router::new(), |router, address| {
            let (storage, handler) = (storage.clone(), address.handler);
            let route = move |params: Result<RawPathParams, RawPathParamsRejection>,
                              request: Request| {
                answer(storage.clone(), identify, clock, handler, params, request)
            };
            router.route(address.path, on(address.method, route))
        })
        .route_layer(DefaultBodyLimit::max(MOST_BODY))
}

async fn answer(
    storage: Arc<Storage>,
    identify: Identify,
    clock: Clock,
    handler: Handler,
    params: Result<RawPathParams, RawPathParamsRejection>,
    request: Request,
) -> Response {
    let mut response = handle(storage, identify, clock, handler, params, request)
        .await
        .unwrap_or_else(Refused::answer);
    // What is said to one member is kept by nothing on the way.
    let never = HeaderValue::from_static("no-store");
    response.headers_mut().insert(header::CACHE_CONTROL, never);
    response
}

/// The caller first: who is not signed in learns nothing about the rest.
async fn handle(
    storage: Arc<Storage>,
    identify: Identify,
    clock: Clock,
    handler: Handler,
    params: Result<RawPathParams, RawPathParamsRejection>,
    request: Request,
) -> Result<Response, Refused> {
    let headers = request.headers().clone();
    let (database, sent) = (storage.clone(), headers.clone());
    let caller = waiting(move || identify(&database, &sent))
        .await?
        .ok_or(Refused::NotSignedIn)?;
    let body = Bytes::from_request(request, &())
        .await
        .map_err(|rejection| match rejection.status() {
            StatusCode::PAYLOAD_TOO_LARGE => Refused::TooLarge,
            _ => Refused::BadRequest,
        })?;
    let asked = Asked {
        named: named(params),
        headers,
        body,
        now: clock(),
    };
    waiting(move || handler(&storage, &caller, &asked)).await?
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
fn named(params: Result<RawPathParams, RawPathParamsRejection>) -> Id {
    params
        .ok()
        .and_then(|params| params.iter().next().and_then(|(_, text)| text.parse().ok()))
        .unwrap_or_else(|| Id::from_bytes([0; 16]))
}

/// Why a request got nothing.
enum Refused {
    NotSignedIn,
    BadRequest,
    TooLarge,
    Unavailable,
    Denied(Denied),
}

impl From<roster::Refused> for Refused {
    fn from(refused: roster::Refused) -> Self {
        Self::Denied(refused.into())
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
            Self::NotSignedIn => (StatusCode::UNAUTHORIZED, "not_signed_in"),
            Self::BadRequest => (StatusCode::BAD_REQUEST, "bad_request"),
            Self::TooLarge => (StatusCode::PAYLOAD_TOO_LARGE, "too_large"),
            Self::Unavailable => unavailable(),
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
    let headers = [(header::CONTENT_TYPE, BYTES)];
    Ok((headers, everything.to_bytes()).into_response())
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

/// What a body holds. Only its form is checked.
fn read<T: Message>(asked: &Asked) -> Result<T, Refused> {
    // A form of another site cannot send this type without being allowed to.
    let kind = asked.headers.get(header::CONTENT_TYPE);
    if !kind.is_some_and(|kind| kind.as_bytes().eq_ignore_ascii_case(BYTES.as_bytes())) {
        return Err(Refused::BadRequest);
    }
    Ok(T::from_bytes(&asked.body)?)
}

fn done() -> Response {
    StatusCode::NO_CONTENT.into_response()
}

#[cfg(test)]
mod tests;
