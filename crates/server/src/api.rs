//! The addresses for members of a household, and their answers.

use std::collections::BTreeMap;
use std::panic;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::body::Bytes;
use axum::extract::rejection::RawPathParamsRejection;
use axum::extract::{DefaultBodyLimit, FromRequest, RawPathParams, Request};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodFilter, on};
use ritournelle_core::{Id, Person, Refusal, Role};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tracing::error;

use crate::storage::Storage;
use crate::storage::households::{self, Caller, Denied, Invitation};
use crate::web;

/// Says who sends a request with these headers, or that nobody is signed in.
pub type Identify = fn(&Storage, &HeaderMap) -> Option<Caller>;

/// Until there are sessions, nobody is signed in.
pub fn nobody(_: &Storage, _: &HeaderMap) -> Option<Caller> {
    None
}

/// Far more than any body that an address takes.
const MOST_BODY: usize = 64 * 1024;

/// What a request asks, once its caller is known.
struct Asked {
    /// What the placeholder of the path names.
    named: Id,
    headers: HeaderMap,
    body: Bytes,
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
    address(MethodFilter::GET, "/api/members", members),
    address(MethodFilter::PUT, "/api/members/{member}/role", change_role),
    address(MethodFilter::DELETE, "/api/members/{member}", remove_member),
    address(MethodFilter::GET, "/api/invitations", invitations),
    address(
        MethodFilter::DELETE,
        "/api/invitations/{invitation}",
        cancel_invitation,
    ),
];

/// The routes of `ADDRESSES`.
pub fn routes<S: Clone + Send + Sync + 'static>(
    storage: Arc<Storage>,
    identify: Identify,
) -> Router<S> {
    ADDRESSES
        .iter()
        .fold(Router::new(), |router, address| {
            let (storage, handler) = (storage.clone(), address.handler);
            let route = move |params: Result<RawPathParams, RawPathParamsRejection>,
                              request: Request| {
                answer(storage.clone(), identify, handler, params, request)
            };
            router.route(address.path, on(address.method, route))
        })
        .route_layer(DefaultBodyLimit::max(MOST_BODY))
}

async fn answer(
    storage: Arc<Storage>,
    identify: Identify,
    handler: Handler,
    params: Result<RawPathParams, RawPathParamsRejection>,
    request: Request,
) -> Response {
    let mut response = handle(storage, identify, handler, params, request)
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
            Self::Denied(Denied::Refused(refusal)) => match refusal {
                Refusal::NotAManager => (StatusCode::FORBIDDEN, "not_a_manager"),
                Refusal::LastManager => (StatusCode::CONFLICT, "last_manager"),
                Refusal::NoLogin => (StatusCode::CONFLICT, "no_login"),
                Refusal::HasLogin => (StatusCode::CONFLICT, "has_login"),
                Refusal::NotAMember | Refusal::UnknownMember => not_found(),
            },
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

fn members(storage: &Storage, caller: &Caller, _: &Asked) -> Result<Response, Refused> {
    let members: Vec<_> = storage.members(caller)?.iter().map(Member::from).collect();
    found("members", members)
}

fn change_role(storage: &Storage, caller: &Caller, asked: &Asked) -> Result<Response, Refused> {
    let to = asked_role(asked).ok_or(Refused::BadRequest)?;
    storage.change_role(caller, asked.named, to)?;
    Ok(done())
}

fn remove_member(storage: &Storage, caller: &Caller, asked: &Asked) -> Result<Response, Refused> {
    storage.remove_member(caller, asked.named)?;
    Ok(done())
}

fn invitations(storage: &Storage, caller: &Caller, _: &Asked) -> Result<Response, Refused> {
    let open = storage.invitations(caller, now())?;
    let open: Vec<_> = open.iter().map(Open::from).collect();
    found("invitations", open)
}

fn cancel_invitation(
    storage: &Storage,
    caller: &Caller,
    asked: &Asked,
) -> Result<Response, Refused> {
    storage.cancel_invitation(caller, asked.named, now())?;
    Ok(done())
}

/// A list under its name, with the fields in the order that they are declared.
fn found(name: &str, list: Vec<impl Serialize>) -> Result<Response, Refused> {
    let body = serde_json::to_string(&BTreeMap::from([(name, list)]));
    // Texts and numbers can always be written.
    let body = body.map_err(|_| Refused::Unavailable)?;
    Ok(web::json(StatusCode::OK, body))
}

fn done() -> Response {
    StatusCode::NO_CONTENT.into_response()
}

/// In whole seconds since 1970.
fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.unwrap_or_default().as_secs() as i64
}

/// The role in a body such as `{"role":"manager"}`, or none for any other.
fn asked_role(asked: &Asked) -> Option<Role> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Body {
        role: String,
    }

    // A form of another site cannot send this type without being allowed to.
    let kind = asked.headers.get(header::CONTENT_TYPE)?.to_str().ok()?;
    let kind = kind.split(';').next()?.trim();
    // `serde` would take a list for the fields too.
    let object = asked.body.trim_ascii_start().starts_with(b"{");
    if !kind.eq_ignore_ascii_case("application/json") || !object {
        return None;
    }
    match serde_json::from_slice::<Body>(&asked.body)
        .ok()?
        .role
        .as_str()
    {
        "manager" => Some(Role::Manager),
        "member" => Some(Role::Member),
        _ => None,
    }
}

/// A member as the answer lists them.
#[derive(Serialize)]
struct Member {
    id: String,
    role: &'static str,
    login: bool,
}

impl From<&Person> for Member {
    fn from(person: &Person) -> Self {
        Self {
            id: person.id.to_string(),
            role: match person.role {
                Role::Manager => "manager",
                Role::Member => "member",
            },
            login: person.login,
        }
    }
}

/// An open invitation as the answer lists it.
#[derive(Serialize)]
struct Open {
    id: String,
    member: Option<String>,
    expires_at: i64,
}

impl From<&Invitation> for Open {
    fn from(invitation: &Invitation) -> Self {
        Self {
            id: invitation.id.to_string(),
            member: invitation.member.map(|member| member.to_string()),
            expires_at: invitation.expires_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;
    use std::pin::Pin;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;
    use std::task::{Context, Poll};
    use std::thread;
    use std::time::Duration;

    use axum::body::{Body, HttpBody, to_bytes};
    use axum::http::{Method, Request, header};
    use axum::routing::get;
    use http_body::Frame;
    use tempfile::TempDir;
    use tokio::runtime::Builder;
    use tower::ServiceExt;

    use super::*;
    use crate::storage::households::{TestHousehold, TestInvitation, TestMember};
    use crate::{log, web};

    /// Where the tests say who asks, as `household:member`.
    const WHO: &str = "x-test-caller";

    fn by_header(_: &Storage, headers: &HeaderMap) -> Option<Caller> {
        let (household, member) = headers.get(WHO)?.to_str().ok()?.split_once(':')?;
        Some(Caller {
            household: household.parse().ok()?,
            member: member.parse().ok()?,
        })
    }

    fn id(n: u8) -> Id {
        Id::from_bytes([n; 16])
    }

    // Household A: a manager, a member, a member without a login, an invitation.
    const A: u8 = 0xa0;
    const ADA: u8 = 0xa1;
    const SAM: u8 = 0xa2;
    const KIM: u8 = 0xa3;
    const OPEN: u8 = 0xa4;
    // Household B, the same.
    const B: u8 = 0xb0;
    const BO: u8 = 0xb1;
    const CLEO: u8 = 0xb2;
    const DEE: u8 = 0xb3;
    const THEIRS: u8 = 0xb4;
    /// The invitation for the member of B who shares an identifier with A.
    const TWINS: u8 = 0xb5;
    /// What no household has.
    const UNKNOWN: u8 = 0xee;

    /// Far enough that the invitations stay open.
    const LATER: i64 = 4_000_000_000;

    const TO_MANAGER: &str = r#"{"role":"manager"}"#;
    const TO_MEMBER: &str = r#"{"role":"member"}"#;

    fn household(
        of: u8,
        [manager, member, added, invitation]: [u8; 4],
        [first, second]: [&'static str; 2],
    ) -> TestHousehold {
        TestHousehold {
            id: id(of),
            members: vec![
                TestMember::manager(id(manager), first),
                TestMember::member(id(member), second),
                TestMember::without_login(id(added)),
            ],
            invitations: vec![TestInvitation {
                id: id(invitation),
                member: None,
                invited_by: id(manager),
                expires_at: LATER,
            }],
        }
    }

    struct Server {
        router: Router,
        storage: Arc<Storage>,
        _folder: TempDir,
    }

    fn only_a() -> Server {
        let folder = tempfile::tempdir().unwrap();
        let storage = Arc::new(Storage::open(folder.path()).unwrap());
        storage.add_test_household(household(A, [ADA, SAM, KIM, OPEN], ["ada", "sam"]));
        let router = web::router_with(storage.clone(), |_| None, "https://example.org/", by_header);
        Server {
            router,
            storage,
            _folder: folder,
        }
    }

    /// With B beside A. B also has a member with the identifier of one of A, as
    /// the database allows: a change that forgets the household reaches both.
    fn server() -> Server {
        let server = only_a();
        let mut other = household(B, [BO, CLEO, DEE, THEIRS], ["bo", "cleo"]);
        other.members.push(TestMember::member(id(SAM), "twin"));
        other.invitations.push(TestInvitation {
            id: id(TWINS),
            member: Some(id(SAM)),
            invited_by: id(BO),
            expires_at: LATER,
        });
        server.storage.add_test_household(other);
        server
    }

    type Answer = (StatusCode, HeaderMap, String);

    /// A request by a member of A, or by nobody, with a JSON body.
    fn request(who: Option<u8>, method: Method, path: &str, body: &str) -> Request<Body> {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(member) = who {
            request = request.header(WHO, format!("{}:{}", id(A), id(member)));
        }
        request.body(Body::from(body.to_owned())).unwrap()
    }

    async fn send(router: &Router, request: Request<Body>) -> Answer {
        let response = router.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let body = to_bytes(body, usize::MAX).await.unwrap();
        let body = String::from_utf8(body.to_vec()).unwrap();
        (parts.status, parts.headers, body)
    }

    async fn ask(
        server: &Server,
        who: Option<u8>,
        method: Method,
        path: &str,
        body: &str,
    ) -> Answer {
        send(&server.router, request(who, method, path, body)).await
    }

    fn method_of(address: &Address) -> Method {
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

    /// What the isolation test puts in the place of a name: one of A, and those
    /// of B. A new name needs its line here.
    fn known(placeholder: &str) -> Option<(u8, &'static [u8])> {
        match placeholder {
            "member" => Some((SAM, &[BO, CLEO, DEE])),
            "invitation" => Some((OPEN, &[THEIRS])),
            _ => None,
        }
    }

    fn filled(path: &str, with: &str) -> String {
        placeholders(path)
            .iter()
            .fold(path.to_owned(), |path, name| {
                path.replace(&format!("{{{name}}}"), with)
            })
    }

    /// All that is stored of B.
    fn of_b(server: &Server) -> String {
        let bo = Caller {
            household: id(B),
            member: id(BO),
        };
        let members = server.storage.members(&bo).unwrap();
        let invitations = server.storage.invitations(&bo, 0).unwrap();
        format!("{members:?} {invitations:?}")
    }

    #[tokio::test]
    async fn no_address_reveals_another_household() {
        for address in ADDRESSES {
            let (path, method) = (address.path, method_of(address));
            let names = placeholders(path);
            let (own, others) = match names.first() {
                Some(name) => known(name).unwrap(),
                None => (UNKNOWN, &[][..]),
            };

            for who in [ADA, SAM] {
                // What a server without B answers to what nobody has.
                let nothing = filled(path, &id(UNKNOWN).to_string());
                let expected =
                    ask(&only_a(), Some(who), method.clone(), &nothing, TO_MANAGER).await;

                let server = server();
                let before = of_b(&server);
                let mut paths = vec![nothing];
                paths.extend(
                    others
                        .iter()
                        .map(|other| filled(path, &id(*other).to_string())),
                );
                // Badly written, one of them not even text.
                for bad in ["nothing", "%FF", &id(own).to_string().to_uppercase()] {
                    paths.push(filled(path, bad));
                }
                // Without a placeholder all of these are the same address.
                paths.dedup();
                for asked in paths {
                    let answer = ask(&server, Some(who), method.clone(), &asked, TO_MANAGER).await;

                    assert_eq!(answer, expected, "{method} {asked} by {who:x}");
                }
                assert_eq!(of_b(&server), before, "{method} {path} by {who:x}");
            }

            // With what is the caller's own it succeeds, so that the above does
            // not pass because everything is refused. The whole answer is that of
            // a server without B, so that it holds nothing of B.
            let own = filled(path, &id(own).to_string());
            let expected = ask(&only_a(), Some(ADA), method.clone(), &own, TO_MANAGER).await;
            let server = server();
            let before = of_b(&server);
            let answer = ask(&server, Some(ADA), method.clone(), &own, TO_MANAGER).await;
            assert!(answer.0.is_success(), "{method} {own}: {answer:?}");
            assert_eq!(answer, expected, "{method} {own}");
            assert_eq!(of_b(&server), before, "{method} {own}");
        }
    }

    /// A route beside `ADDRESSES` could answer for a member, and the isolation
    /// test would not ask it anything.
    #[test]
    fn web_adds_no_address_beside_health_and_about() {
        // Without spaces, so that the layout does not matter.
        let source: String = include_str!("web.rs").split_whitespace().collect();
        let (program, _tests) = source.split_once("#[cfg(test)]modtests{").unwrap();
        let mut rest = program.to_owned();
        for named in [
            r#".route("/api/health",get(health))"#,
            r#".route("/api/about",get(about_this_server))"#,
            ".merge(api::routes(storage.clone(),identify))",
            ".fallback(other)",
        ] {
            assert!(rest.contains(named), "{named}");
            rest = rest.replacen(named, "", 1);
        }
        for adds in ["route", "nest", "merge", "fallback"] {
            for call in [format!(".{adds}"), format!("::{adds}")] {
                assert!(!rest.contains(&call), "web.rs adds an address with {call}");
            }
        }
    }

    #[test]
    fn every_placeholder_is_known_to_the_isolation_test() {
        for address in ADDRESSES {
            let names = placeholders(address.path);
            // Only the first one is read.
            assert!(names.len() <= 1, "{}", address.path);
            for name in names {
                assert!(known(name).is_some(), "{{{name}}} in {}", address.path);
            }
        }
    }

    fn assert_refused(answer: &Answer, status: StatusCode, error: &str, asked: &str) {
        assert_eq!(answer.0, status, "{asked}");
        assert_eq!(answer.2, format!(r#"{{"error":"{error}"}}"#), "{asked}");
        assert_eq!(answer.1[header::CACHE_CONTROL], "no-store", "{asked}");
        assert_eq!(
            answer.1[header::CONTENT_TYPE],
            "application/json",
            "{asked}"
        );
    }

    #[tokio::test]
    async fn no_address_answers_without_a_caller() {
        let server = server();
        let too_large = "x".repeat(MOST_BODY + 1);
        for address in ADDRESSES {
            for name in [id(SAM).to_string(), "%FF".to_owned()] {
                for body in [TO_MANAGER, "nonsense", &too_large] {
                    let path = filled(address.path, &name);

                    let answer = ask(&server, None, method_of(address), &path, body).await;

                    assert_refused(&answer, StatusCode::UNAUTHORIZED, "not_signed_in", &path);
                }
            }
        }
    }

    #[tokio::test]
    async fn the_running_program_accepts_no_caller() {
        let server = server();
        let router = web::router(server.storage.clone(), |_| None, "https://example.org/");
        for address in ADDRESSES {
            let path = filled(address.path, &id(SAM).to_string());

            let asked = request(Some(ADA), method_of(address), &path, TO_MANAGER);
            let answer = send(&router, asked).await;

            assert_refused(&answer, StatusCode::UNAUTHORIZED, "not_signed_in", &path);
        }
    }

    fn role_of(member: u8) -> String {
        format!("/api/members/{}/role", id(member))
    }

    #[tokio::test]
    async fn a_demoted_manager_is_refused_at_once() {
        let server = server();
        let made = ask(&server, Some(ADA), Method::PUT, &role_of(SAM), TO_MANAGER).await;
        assert_eq!(made.0, StatusCode::NO_CONTENT);
        let before = ask(&server, Some(SAM), Method::GET, "/api/invitations", "").await;
        assert_eq!(before.0, StatusCode::OK);

        let demoted = ask(&server, Some(ADA), Method::PUT, &role_of(SAM), TO_MEMBER).await;
        let after = ask(&server, Some(SAM), Method::GET, "/api/invitations", "").await;

        assert_eq!(demoted.0, StatusCode::NO_CONTENT);
        assert_refused(&after, StatusCode::FORBIDDEN, "not_a_manager", "after");
    }

    #[tokio::test]
    async fn a_member_made_manager_sees_the_open_invitations() {
        let server = server();
        let made = ask(&server, Some(ADA), Method::PUT, &role_of(SAM), TO_MANAGER).await;
        assert_eq!((made.0, made.2.as_str()), (StatusCode::NO_CONTENT, ""));
        assert_eq!(made.1[header::CACHE_CONTROL], "no-store");

        let invitations = ask(&server, Some(SAM), Method::GET, "/api/invitations", "").await;
        let members = ask(&server, Some(SAM), Method::GET, "/api/members", "").await;

        let (open, ada, sam, kim) = (id(OPEN), id(ADA), id(SAM), id(KIM));
        for (answer, body) in [
            (
                invitations,
                format!(
                    r#"{{"invitations":[{{"id":"{open}","member":null,"expires_at":{LATER}}}]}}"#
                ),
            ),
            (
                members,
                format!(
                    r#"{{"members":[{{"id":"{ada}","role":"manager","login":true}},{{"id":"{sam}","role":"manager","login":true}},{{"id":"{kim}","role":"member","login":false}}]}}"#
                ),
            ),
        ] {
            assert_eq!(answer.0, StatusCode::OK);
            assert_eq!(answer.2, body);
            assert_eq!(answer.1[header::CACHE_CONTROL], "no-store");
            assert_eq!(answer.1[header::CONTENT_TYPE], "application/json");
        }
    }

    #[tokio::test]
    async fn an_invitation_names_the_member_that_it_is_for() {
        let server = server();
        server.storage.add_test_household(TestHousehold {
            id: id(1),
            members: vec![
                TestMember::manager(id(2), "eve"),
                TestMember::without_login(id(3)),
            ],
            invitations: vec![TestInvitation {
                id: id(4),
                member: Some(id(3)),
                invited_by: id(2),
                expires_at: LATER,
            }],
        });
        let mut asked = request(None, Method::GET, "/api/invitations", "");
        let eve = format!("{}:{}", id(1), id(2)).parse().unwrap();
        asked.headers_mut().insert(WHO, eve);

        let answer = send(&server.router, asked).await;

        let named = format!(r#""member":"{}""#, id(3));
        assert!(answer.2.contains(&named), "{}", answer.2);
    }

    #[tokio::test]
    async fn every_refusal_has_its_answer() {
        use Method as M;
        let server = server();
        let (ada, sam) = (format!("/api/members/{}", id(ADA)), role_of(SAM));
        let (kim, unknown) = (role_of(KIM), role_of(UNKNOWN));
        let forbidden = StatusCode::FORBIDDEN;
        let not_found = StatusCode::NOT_FOUND;
        let conflict = StatusCode::CONFLICT;

        for (who, method, path, body, status, error) in [
            (SAM, M::DELETE, &*ada, "", forbidden, "not_a_manager"),
            (ADA, M::PUT, &unknown, TO_MEMBER, not_found, "not_found"),
            (
                ADA,
                M::PUT,
                "/api/members/x/role",
                TO_MEMBER,
                not_found,
                "not_found",
            ),
            // A caller who is not in the household any more.
            (UNKNOWN, M::GET, "/api/members", "", not_found, "not_found"),
            (ADA, M::DELETE, &ada, "", conflict, "last_manager"),
            (
                ADA,
                M::PUT,
                &role_of(ADA),
                TO_MEMBER,
                conflict,
                "last_manager",
            ),
            (ADA, M::PUT, &kim, TO_MANAGER, conflict, "no_login"),
        ] {
            let answer = ask(&server, Some(who), method, path, body).await;

            assert_refused(&answer, status, error, path);
        }

        // No address refuses with this one yet.
        let answer = Refused::from(Denied::Refused(Refusal::HasLogin)).answer();
        assert_eq!(answer.status(), conflict);
        let body = to_bytes(answer.into_body(), usize::MAX).await.unwrap();
        assert_eq!(&body[..], br#"{"error":"has_login"}"#);

        let padded = |length: usize| TO_MEMBER.to_owned() + &" ".repeat(length - TO_MEMBER.len());
        let answer = ask(&server, Some(ADA), M::PUT, &sam, &padded(MOST_BODY)).await;
        assert_eq!(answer.0, StatusCode::NO_CONTENT, "64 KiB");
        // To every caller alike, whatever the address names.
        for who in [ADA, SAM] {
            for path in [&*sam, &unknown, "/api/members/x/role"] {
                let body = padded(MOST_BODY + 1);
                let answer = ask(&server, Some(who), M::PUT, path, &body).await;
                assert_refused(&answer, StatusCode::PAYLOAD_TOO_LARGE, "too_large", path);

                for body in [
                    "",
                    "manager",
                    r#""manager""#,
                    r#"["manager"]"#,
                    "{}",
                    r#"{"role":"owner"}"#,
                    r#"{"role":"Manager"}"#,
                    r#"{"role":{"manager":null}}"#,
                    r#"{"role":true}"#,
                    r#"{"role":"manager","of":"all"}"#,
                    r#"{"role":"owner","role":"manager"}"#,
                    r#"{"role":"manager"} and more"#,
                ] {
                    let answer = ask(&server, Some(who), M::PUT, path, body).await;

                    assert_refused(&answer, StatusCode::BAD_REQUEST, "bad_request", body);
                }
            }
        }
    }

    #[tokio::test]
    async fn a_body_has_to_say_that_it_is_json() {
        let server = server();
        for (kind, status) in [
            (None, StatusCode::BAD_REQUEST),
            // What a form of another site can send.
            (Some("text/plain"), StatusCode::BAD_REQUEST),
            (
                Some("application/x-www-form-urlencoded"),
                StatusCode::BAD_REQUEST,
            ),
            (Some("application/jsonp"), StatusCode::BAD_REQUEST),
            (
                Some("Application/JSON; charset=utf-8"),
                StatusCode::NO_CONTENT,
            ),
        ] {
            let mut asked = request(Some(ADA), Method::PUT, &role_of(SAM), TO_MEMBER);
            asked.headers_mut().remove(header::CONTENT_TYPE);
            if let Some(kind) = kind {
                let kind = kind.parse().unwrap();
                asked.headers_mut().insert(header::CONTENT_TYPE, kind);
            }

            let answer = send(&server.router, asked).await;

            assert_eq!(answer.0, status, "{kind:?}");
        }
    }

    #[tokio::test]
    async fn a_method_that_an_address_does_not_have_is_refused() {
        let server = server();
        for address in ADDRESSES {
            let path = filled(address.path, &id(SAM).to_string());

            let answer = ask(&server, Some(ADA), Method::PATCH, &path, "").await;

            assert_eq!(answer.0, StatusCode::METHOD_NOT_ALLOWED, "{path}");
            assert_eq!(answer.1["x-content-type-options"], "nosniff", "{path}");
        }
    }

    #[tokio::test]
    async fn a_database_that_fails_is_unavailable_and_said_once() {
        let server = server();
        server.storage.break_households();
        let (log, _guard) = crate::log::captured::start("info");

        let answer = ask(
            &server,
            Some(ADA),
            Method::DELETE,
            &format!("/api/members/{}", id(SAM)),
            "",
        )
        .await;

        let unavailable = StatusCode::SERVICE_UNAVAILABLE;
        assert_refused(&answer, unavailable, "unavailable", "broken");
        let log = log.text();
        let errors: Vec<_> = log.lines().filter(|line| line.contains("ERROR")).collect();
        assert_eq!(errors.len(), 1, "{log}");
        assert!(errors[0].contains("Unknown"), "{log}");
        // Neither what was asked nor what the database says.
        for hidden in [&id(A).to_string(), &id(SAM).to_string(), "member", "gone"] {
            assert!(
                !log.replace("/api/members/{member}", "").contains(hidden),
                "{log}"
            );
        }
    }

    /// As `by_header`, but it asks the database first, as sessions will.
    fn by_header_after_the_database(storage: &Storage, headers: &HeaderMap) -> Option<Caller> {
        storage.is_well();
        by_header(storage, headers)
    }

    #[test]
    fn a_database_that_makes_wait_does_not_hold_up_other_requests() {
        let runtime = Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        // The first waits to learn who asks, the second for what is asked.
        for identify in [by_header_after_the_database as Identify, by_header] {
            let server = server();
            let storage = server.storage.clone();
            let router = web::router_with(storage, |_| None, "https://example.org/", identify);

            let busy = server.storage.hold_database();
            let member = router.clone();
            let waiting = runtime.spawn(async move {
                let asked = request(Some(ADA), Method::GET, "/api/members", "");
                send(&member, asked).await.0
            });
            // Time for the request to reach the database.
            thread::sleep(Duration::from_millis(200));
            let (answered, about) = mpsc::channel();
            runtime.spawn(async move {
                let asked = request(None, Method::GET, "/api/about", "");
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
            for (who, read) in [(None, false), (Some(ADA), true)] {
                let noted = Arc::new(AtomicBool::new(false));
                let mut asked = request(who, method_of(address), &path, "");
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
        let storage = server.storage.clone();
        let route = move |params: Result<RawPathParams, RawPathParamsRejection>,
                          request: axum::extract::Request| {
            answer(storage.clone(), by_header, crash, params, request)
        };
        let router = log::requests(Router::new().route("/crash", get(route)));

        let asked = request(Some(ADA), Method::GET, "/crash", "");
        let (status, _, body) = send(&router, asked).await;

        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(body, r#"{"error":"internal"}"#);
    }
}
