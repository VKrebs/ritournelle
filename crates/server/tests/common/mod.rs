//! Runs the real program for a test.

// A panic fails the test. Clippy sees this only in the test functions themselves.
#![allow(clippy::unwrap_used)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(20);

pub fn program() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ritournelle"));
    // Settings of the person who runs the tests must not reach the program.
    command
        .env_remove("RITOURNELLE_DATA")
        .env_remove("RITOURNELLE_LISTEN");
    command
}

/// A running `ritournelle serve`, killed when dropped, also when a test panics.
pub struct Server {
    pub address: SocketAddr,
    child: Child,
    log: Option<JoinHandle<String>>,
}

impl Server {
    pub fn start(folder: &Path) -> Server {
        Server::start_on(folder, "127.0.0.1:0")
    }

    pub fn start_on(folder: &Path, listen: &str) -> Server {
        let mut child = program()
            .arg("serve")
            .env("RITOURNELLE_DATA", folder)
            .env("RITOURNELLE_LISTEN", listen)
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let errors = child.stderr.take().unwrap();
        let (found, address) = mpsc::channel();
        // Reads until the program ends, so that it never waits for a reader.
        let log = thread::spawn(move || {
            let mut log = String::new();
            for line in BufReader::new(errors).lines().map_while(Result::ok) {
                if let Some(address) = line.strip_prefix("Listening on http://") {
                    let _ = found.send(address.parse::<SocketAddr>());
                }
                log.push_str(&line);
                log.push('\n');
            }
            log
        });
        let mut server = Server {
            address: SocketAddr::from(([0, 0, 0, 0], 0)),
            child,
            log: Some(log),
        };
        server.address = address
            .recv_timeout(PATIENCE)
            .expect("the server did not say where it listens")
            .unwrap();
        server
    }

    /// The status, the headers with their names in lower case, and the body.
    pub fn get(&self, path: &str) -> (u16, Vec<(String, String)>, String) {
        let mut stream = TcpStream::connect(self.address).unwrap();
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).unwrap();
        let answer = String::from_utf8_lossy(&answer);
        let (head, body) = answer.split_once("\r\n\r\n").unwrap();
        let mut lines = head.lines();
        let status = lines.next().unwrap().split(' ').nth(1).unwrap();
        let headers = lines
            .map(|line| {
                let (name, value) = line.split_once(':').unwrap();
                (name.to_lowercase(), value.trim().to_owned())
            })
            .collect();
        (status.parse().unwrap(), headers, body.to_owned())
    }

    /// Asks the server to stop, and gives its exit code and everything it logged.
    pub fn stop(mut self) -> (Option<i32>, String) {
        // Windows has no signal that another program can send this simply.
        #[cfg(unix)]
        {
            let asked = Command::new("kill")
                .args(["-TERM", &self.child.id().to_string()])
                .status()
                .unwrap();
            assert!(asked.success());
        }
        #[cfg(not(unix))]
        self.child.kill().unwrap();
        let status = wait(&mut self.child);
        let log = self.log.take().unwrap().join().unwrap();
        (status.code(), log)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // Both fail when the server has already stopped, which is fine.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Waits for a program to end, and fails the test rather than waiting forever.
pub fn wait(child: &mut Child) -> ExitStatus {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if start.elapsed() > PATIENCE {
            let _ = child.kill();
            panic!("the program did not end");
        }
        thread::sleep(Duration::from_millis(20));
    }
}
