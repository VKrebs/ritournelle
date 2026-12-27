mod common;

use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::process::Stdio;
use std::thread;
use std::time::Duration;
#[cfg(unix)]
use std::time::Instant;

use common::{Server, program, wait};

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
    // The page may not be built, but no file outside it is ever sent.
    for path in ["/../Cargo.toml", "/..%2fpackage.json", "//etc/passwd"] {
        let (_, _, body) = server.get(path);
        assert!(!body.contains("[package]"), "{path}: {body}");
        assert!(!body.contains("devDependencies"), "{path}: {body}");
        assert!(!body.contains("root:"), "{path}: {body}");
    }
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
