mod common;

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::process::Stdio;
use std::thread;
use std::time::Duration;
#[cfg(unix)]
use std::time::Instant;

use common::{Server, code_in, cookie_in, program, send, wait};
use getrandom::SysRng;
use getrandom::rand_core::UnwrapErr;
use ritournelle_core::device::{DeviceName, set_up};
use ritournelle_core::unlock::{Means, UserName, Work, from_password, unlock};
use ritournelle_core::wire::{AskWork, Message, SignIn, SignedIn};
use ritournelle_core::{Profile, Settings};

#[test]
fn starts_answers_and_stops_cleanly() {
    let folder = tempfile::tempdir().unwrap();
    let server = Server::start(folder.path());
    assert_ne!(server.address.port(), 0);

    let (status, headers, body) = server.get("/api/health");

    assert_eq!(status, 200);
    let json = ("content-type".to_owned(), "application/json".to_owned());
    assert!(headers.contains(&json), "{headers:?}");
    assert_eq!(body, r#"{"status":"ok"}"#);
    #[cfg(unix)]
    {
        let asked = Instant::now();
        let (code, log) = server.stop();
        assert_eq!(code, Some(0), "{log}");
        assert!(asked.elapsed() < Duration::from_secs(5));
        assert_eq!(log.matches("Stopping").count(), 1, "{log}");
    }
}

#[cfg(unix)]
#[test]
fn an_unfinished_request_does_not_keep_the_server_from_stopping() {
    let folder = tempfile::tempdir().unwrap();
    let server = Server::start(folder.path());
    let mut stream = TcpStream::connect(server.address).unwrap();
    stream.write_all(b"GET / HTTP/1.1\r\nHost: loc").unwrap();
    // Lets the server start on the request.
    thread::sleep(Duration::from_millis(200));

    let asked = Instant::now();
    let (code, log) = server.stop();

    assert_eq!(code, Some(0), "{log}");
    assert!(asked.elapsed() < Duration::from_secs(8), "{log}");
}

#[test]
fn health_command_succeeds_only_while_the_server_runs() {
    let health = |address: SocketAddr| {
        program()
            .args(["health", "--listen", &address.to_string()])
            .output()
            .unwrap()
    };

    for listen in ["127.0.0.1:0", "0.0.0.0:0"] {
        let folder = tempfile::tempdir().unwrap();
        let server = Server::start_on(folder.path(), listen);
        let address = server.address;

        let running = health(address);
        assert!(running.status.success(), "{running:?}");

        server.stop();
        let stopped = health(address);
        assert!(!stopped.status.success(), "{stopped:?}");
        let message = String::from_utf8_lossy(&stopped.stderr);
        assert!(message.contains("ritournelle serve"), "{message}");
    }
}

#[test]
fn a_second_server_on_the_same_folder_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let first = Server::start(folder.path());

    let mut second = program()
        .args(["serve", "--listen", "127.0.0.1:0", "--data"])
        .arg(folder.path())
        // An error that ends the program is printed however little is logged.
        .env("RITOURNELLE_LOG", "off")
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let status = wait(&mut second);

    assert!(!status.success());
    let mut message = String::new();
    second
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut message)
        .unwrap();
    assert!(message.contains("already using"), "{message}");
    assert_eq!(first.get("/api/health").0, 200);
}

#[test]
fn data_is_still_there_after_a_restart() {
    let folder = tempfile::tempdir().unwrap();
    let database = folder.path().join("ritournelle.sqlite");
    Server::start(folder.path()).stop();
    let before = fs::read(&database).unwrap();
    // The database holds the second it was made, so a new one would differ.
    thread::sleep(Duration::from_millis(1100));

    let server = Server::start(folder.path());

    assert_eq!(server.get("/api/health").0, 200);
    server.stop();
    assert_eq!(fs::read(&database).unwrap(), before);
}

#[test]
fn the_log_holds_nothing_from_a_request() {
    const MARKER: &str = "s3cret-marker";
    let folder = tempfile::tempdir().unwrap();
    let server = Server::start_logging(folder.path(), "trace");
    let headers = format!(
        "User-Agent: {MARKER}\r\nReferer: http://{MARKER}/{MARKER}\r\n\
         Cookie: session={MARKER}\r\nAuthorization: Bearer {MARKER}\r\n\
         X-Forwarded-For: {MARKER}\r\nConnection: close\r\n"
    );
    let to = |host: &str, line: String| {
        format!("{line} HTTP/1.1\r\nHost: {host}\r\n{headers}\r\n").into_bytes()
    };
    let ask = |line: String| to("localhost", line);
    let raw = |text: String| text.into_bytes();
    let long = "a".repeat(8_000);
    let too_long = "a".repeat(70_000);
    let far_too_long = "a".repeat(1_000_000);

    // Each with how its answer begins, so that none can go untried.
    let requests = [
        // Answered.
        ("200", ask(format!("GET /api/health?{MARKER}={MARKER}"))),
        ("404", ask(format!("GET /assets/{MARKER}"))),
        // An address of the page: 503 when the program has no web page.
        ("", ask(format!("GET /{MARKER}?{MARKER}"))),
        // Refused.
        ("404", ask(format!("GET /api/{MARKER}"))),
        // Not from the page of the app.
        ("403", ask(format!("POST /api/health?{MARKER}"))),
        ("405", ask(format!("{MARKER} /{MARKER}"))),
        // A host that is not this server's.
        (
            "200",
            to(&format!("{MARKER}.example"), "GET /api/health".into()),
        ),
        // Very long addresses, the second more than the server accepts.
        ("404", ask(format!("GET /api/{MARKER}{long}"))),
        ("414", ask(format!("GET /{MARKER}{too_long}"))),
        // Not valid HTTP.
        ("400", raw(format!("{MARKER}\r\n\r\n"))),
        ("400", raw(format!("GET /{MARKER} {MARKER}\r\n\r\n"))),
        (
            "400",
            raw(format!("GET /{MARKER} HTTP/1.1\r\n{MARKER}\r\n\r\n")),
        ),
        (
            "400",
            raw(format!(
                "GET / HTTP/1.1\r\nContent-Length: {MARKER}\r\n\r\n"
            )),
        ),
    ];
    let mut ports = Vec::new();
    for (status, bytes) in &requests {
        let (port, answer) = send(server.address, bytes, false);
        let expected = format!("HTTP/1.1 {status}");
        assert!(answer.starts_with(&expected), "{status}: {answer}");
        ports.push(port);
    }
    // Far more than the server reads: the connection may be reset before its
    // answer arrives.
    let endless = ask(format!("GET /{MARKER}{far_too_long}"));
    ports.push(send(server.address, &endless, false).0);
    // Cut off in the headers, and in the body.
    for cut in [
        format!("GET /{MARKER} HTTP/1.1\r\nCookie: {MARKER}"),
        format!("POST /{MARKER} HTTP/1.1\r\nContent-Length: 999\r\n\r\n{MARKER}"),
        format!("GET /{MARKER} HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n{MARKER}\r\n"),
    ] {
        ports.push(send(server.address, cut.as_bytes(), true).0);
    }
    assert_eq!(server.get("/api/health").0, 200);

    let (_, log) = server.stop();

    // The requests were logged, so their absence below means something.
    for line in [
        "GET /api/health 200 ",
        "GET (page) ",
        "GET (unknown) 404 ",
        "POST /api/health 403 ",
        "(other) (page) 405 ",
    ] {
        assert!(log.contains(line), "{line}: {log}");
    }
    assert!(!log.to_lowercase().contains(MARKER), "{log}");
    for port in ports {
        assert!(!log.contains(&format!("127.0.0.1:{port}")), "{port}: {log}");
    }
}

#[test]
fn an_unusable_log_setting_stops_the_start() {
    let folder = tempfile::tempdir().unwrap();

    let mut server = program()
        .args(["serve", "--listen", "127.0.0.1:0", "--data"])
        .arg(folder.path())
        .env("RITOURNELLE_LOG", "loud")
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let status = wait(&mut server);

    assert!(!status.success());
    let mut message = String::new();
    let mut errors = server.stderr.take().unwrap();
    errors.read_to_string(&mut message).unwrap();
    assert!(message.contains("RITOURNELLE_LOG"), "{message}");
    assert!(message.contains("info,hyper=debug"), "{message}");
}

#[test]
fn the_source_is_the_projects_own_unless_the_owner_names_another() {
    let source = |arguments: &[&str], settings: &[(&str, &str)]| {
        let folder = tempfile::tempdir().unwrap();
        let server = Server::start_with(folder.path(), arguments, settings);
        let (status, headers, body) = server.get("/api/about");
        assert_eq!(status, 200);
        let json = ("content-type".to_owned(), "application/json".to_owned());
        assert!(headers.contains(&json), "{headers:?}");
        body
    };
    const SETTING: (&str, &str) = ("RITOURNELLE_SOURCE", "https://example.org/from-env");

    // The version of this build ends in `-dev`.
    let own = r#"{"source":"https://github.com/VKrebs/ritournelle/tree/main"}"#;
    assert_eq!(source(&[], &[]), own);
    assert_eq!(
        source(&[], &[SETTING]),
        r#"{"source":"https://example.org/from-env"}"#
    );
    assert_eq!(
        source(&["--source", "http://nas.local:3000/me?a=1#b"], &[SETTING]),
        r#"{"source":"http://nas.local:3000/me?a=1#b"}"#
    );
}

#[test]
fn a_source_that_is_not_a_web_address_stops_the_start() {
    for value in [
        "javascript:alert(1)",
        "example.org",
        "",
        "https://someone:s3cret-marker@example.org/",
        "https://git:s3cret-marker@git:3000/me/repo",
    ] {
        let folder = tempfile::tempdir().unwrap();
        let data = folder.path().join("data");

        let mut server = program()
            .args(["serve", "--listen", "127.0.0.1:0", "--data"])
            .arg(&data)
            .env("RITOURNELLE_SOURCE", value)
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let status = wait(&mut server);

        assert!(!status.success(), "{value}");
        let mut message = String::new();
        let mut errors = server.stderr.take().unwrap();
        errors.read_to_string(&mut message).unwrap();
        for part in ["RITOURNELLE_SOURCE", "https://", "http://"] {
            assert!(message.contains(part), "{value}: {message}");
        }
        assert!(!message.contains("s3cret-marker"), "{message}");
        // Refused before anything is done with the data.
        assert!(!data.exists(), "{value}");
    }
}

#[test]
fn a_household_is_set_up_and_still_there_after_a_restart() {
    const PASSWORD: &str = "four unrelated words here";
    let state = |server: &Server, cookie: &str| {
        let (status, _, body) = server.ask("GET", "/api/session", &[("Cookie", cookie)], b"");
        assert_eq!(status, 200);
        String::from_utf8(body).unwrap()
    };
    let folder = tempfile::tempdir().unwrap();
    let server = Server::start(folder.path());
    let code = server.setup_code();
    assert_eq!(state(&server, "none=1"), r#"{"state":"new"}"#);

    let settings = Settings {
        name: "Rue des Lilas".into(),
        time_zone: "Europe/Paris".into(),
        first_day: 1,
    };
    let profile = Profile { name: "Ada".into() };
    let user_name = UserName::parse("ada").unwrap();
    let device = DeviceName::parse("Firefox, Linux").unwrap();
    let mut rng = UnwrapErr(SysRng);
    let made = set_up(settings, profile, user_name.clone(), PASSWORD, &mut rng);
    let message = made.unwrap().0.message(&code.to_lowercase(), &device);
    let (status, headers, _) = server.ask("POST", "/api/setup", &[], &message.to_bytes());
    assert_eq!(status, 204);
    let cookie = cookie_in(&headers).to_owned();
    assert_eq!(state(&server, &cookie), r#"{"state":"signed_in"}"#);

    let backup = program()
        .args(["backup", "-", "--data"])
        .arg(folder.path())
        .output()
        .unwrap();
    assert!(backup.status.success(), "{backup:?}");
    // The code is said once, and is nowhere else.
    let has = |content: &[u8]| {
        content
            .windows(code.len())
            .any(|part| part == code.as_bytes())
    };
    assert!(!has(&backup.stdout));
    let (_, log) = server.stop();
    assert_eq!(log.matches(&code).count(), 1, "{log}");
    for entry in fs::read_dir(folder.path()).unwrap() {
        assert!(!has(&fs::read(entry.unwrap().path()).unwrap()));
    }

    let server = Server::start(folder.path());

    assert_eq!(state(&server, &cookie), r#"{"state":"signed_in"}"#);
    let ask = AskWork {
        user_name: user_name.clone(),
    };
    let (_, _, work) = server.ask("POST", "/api/session/work", &[], &ask.to_bytes());
    let work = Work::from_bytes(&work).unwrap();
    let (proof, key) = from_password(&user_name, PASSWORD, &work).unwrap();
    let sign_in = SignIn {
        user_name,
        proof,
        device,
    };
    let (status, headers, given) = server.ask("POST", "/api/session", &[], &sign_in.to_bytes());
    assert_eq!(status, 200);
    assert_eq!(
        state(&server, cookie_in(&headers)),
        r#"{"state":"signed_in"}"#
    );
    let given = SignedIn::from_bytes(&given).unwrap();
    let (household, member) = (given.household, given.member);
    unlock(household, member, Means::Password, &key, &given.lock).unwrap();
    // It is not new any more, so it says nothing.
    let (_, log) = server.stop();
    assert!(!log.contains("code"), "{log}");
    assert!(!log.lines().any(|line| code_in(line).is_some()), "{log}");
}

#[test]
fn the_code_is_said_even_when_the_log_is_off() {
    let folder = tempfile::tempdir().unwrap();
    let said = || {
        let mut server = program()
            .args(["serve", "--listen", "127.0.0.1:0", "--data"])
            .arg(folder.path())
            .env("RITOURNELLE_LOG", "off")
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = BufReader::new(server.stderr.take().unwrap()).lines();
        let lines: Vec<_> = lines.take(3).map(Result::unwrap).collect();
        server.kill().unwrap();
        server.wait().unwrap();
        lines
    };

    let (first, second) = (said(), said());

    assert!(first[0].contains("enter this code"), "{first:?}");
    let codes = [&first[1], &second[1]].map(|line| code_in(line).unwrap().to_owned());
    // Each start makes another one.
    assert_ne!(codes[0], codes[1]);
}

/// As when the program that started it reads nothing of it.
#[test]
fn a_server_runs_on_when_nobody_reads_what_it_says() {
    // How the server ended by itself, or `None` once it answers and still runs.
    let end = || {
        let folder = tempfile::tempdir().unwrap();
        // Free a moment ago: with nothing to read, the server cannot say which it takes.
        let free = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = free.local_addr().unwrap();
        drop(free);
        let mut server = program()
            .args(["serve", "--listen", &address.to_string(), "--data"])
            .arg(folder.path())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        drop(server.stderr.take());

        let outcome = (0..100).find_map(|_| {
            thread::sleep(Duration::from_millis(50));
            let asked = ["health", "--listen", &address.to_string()];
            let healthy = program().args(asked).output().unwrap().status.success();
            // Asked last: what answers may be another server that took the port.
            let ended = server.try_wait().unwrap();
            (healthy || ended.is_some()).then_some(ended)
        });

        let _ = server.kill();
        let _ = server.wait();
        outcome.expect("the server runs, but does not answer")
    };

    // Another test may have taken the port since, and then the server rightly ends. One
    // that ends each time has another reason.
    let ends: Vec<_> = (0..3).map_while(|_| end()).collect();

    assert!(ends.len() < 3, "the server ended each time: {ends:?}");
}
