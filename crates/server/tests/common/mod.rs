//! Runs the real program for a test.

// Each file of tests uses its own part of this.
#![allow(dead_code)]
// A panic fails the test. Clippy sees this only in the test functions themselves.
#![allow(clippy::unwrap_used)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(20);

pub fn program() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ritournelle"));
    // Settings of the person who runs the tests must not reach the program.
    command
        .env_remove("RITOURNELLE_DATA")
        .env_remove("RITOURNELLE_LISTEN")
        .env_remove("RITOURNELLE_LOG")
        .env_remove("RITOURNELLE_BACKUP_PASSPHRASE")
        .env_remove("RITOURNELLE_SOURCE")
        .env_remove("RITOURNELLE_COMPOSE");
    command
}

/// A running `ritournelle serve`, killed when dropped, also when a test panics.
pub struct Server {
    pub address: SocketAddr,
    child: Child,
    log: Option<JoinHandle<String>>,
    code: Receiver<String>,
}

impl Server {
    pub fn start(folder: &Path) -> Server {
        Server::start_on(folder, "127.0.0.1:0")
    }

    pub fn start_on(folder: &Path, listen: &str) -> Server {
        let mut command = program();
        command.env("RITOURNELLE_LISTEN", listen);
        Server::run(command, folder, &[])
    }

    /// With these arguments and settings besides those of every start.
    pub fn start_with(folder: &Path, arguments: &[&str], settings: &[(&str, &str)]) -> Server {
        let mut command = program();
        command
            .env("RITOURNELLE_LISTEN", "127.0.0.1:0")
            .envs(settings.iter().copied());
        Server::run(command, folder, arguments)
    }

    pub fn start_logging(folder: &Path, log: &str) -> Server {
        let mut command = program();
        command
            .env("RITOURNELLE_LISTEN", "127.0.0.1:0")
            .env("RITOURNELLE_LOG", log);
        Server::run(command, folder, &[])
    }

    fn run(mut command: Command, folder: &Path, arguments: &[&str]) -> Server {
        let mut child = command
            .arg("serve")
            .args(arguments)
            .env("RITOURNELLE_DATA", folder)
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let errors = child.stderr.take().unwrap();
        let (found, address) = mpsc::channel();
        let (said, code) = mpsc::channel();
        // Reads until the program ends, so that it never waits for a reader.
        let log = thread::spawn(move || {
            let mut log = String::new();
            for line in BufReader::new(errors).lines().map_while(Result::ok) {
                // The time and the level come first.
                if let Some((_, address)) = line.split_once("Listening on http://") {
                    let _ = found.send(address.parse::<SocketAddr>());
                }
                if let Some(code) = code_in(&line) {
                    let _ = said.send(code.to_owned());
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
            code,
        };
        server.address = address
            .recv_timeout(PATIENCE)
            .expect("the server did not say where it listens")
            .unwrap();
        server
    }

    /// The status, the headers with their names in lower case, and the body.
    pub fn get(&self, path: &str) -> (u16, Vec<(String, String)>, String) {
        let (status, headers, body) = self.ask("GET", path, &[], b"");
        (status, headers, String::from_utf8_lossy(&body).into_owned())
    }

    /// The same for any request, as the page of the app makes it.
    pub fn ask(
        &self,
        method: &str,
        path: &str,
        more: &[(&str, &str)],
        body: &[u8],
    ) -> (u16, Vec<(String, String)>, Vec<u8>) {
        let mut head = format!(
            "{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\
             Sec-Fetch-Site: same-origin\r\nContent-Type: application/octet-stream\r\n\
             Content-Length: {}\r\n",
            body.len()
        );
        for (name, value) in more {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        let mut stream = TcpStream::connect(self.address).unwrap();
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
        let sent = [head.as_bytes(), b"\r\n", body].concat();
        stream.write_all(&sent).unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).unwrap();
        let end = answer.windows(4).position(|four| four == b"\r\n\r\n");
        let (head, body) = answer.split_at(end.unwrap());
        let head = String::from_utf8(head.to_vec()).unwrap();
        let mut lines = head.lines();
        let status = lines.next().unwrap().split(' ').nth(1).unwrap();
        let headers = lines
            .map(|line| {
                let (name, value) = line.split_once(':').unwrap();
                (name.to_lowercase(), value.trim().to_owned())
            })
            .collect();
        (status.parse().unwrap(), headers, body[4..].to_vec())
    }

    /// The setup code that a new server says, once it did.
    pub fn setup_code(&self) -> String {
        let code = self.code.recv_timeout(PATIENCE);
        code.expect("the server did not say a setup code")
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

/// The setup code, if this line says it.
pub fn code_in(line: &str) -> Option<&str> {
    let code = line.strip_prefix("    ")?;
    let groups: Vec<_> = code.split('-').collect();
    let sound = |group: &&str| group.len() == 4 && group.bytes().all(|b| b.is_ascii_alphanumeric());
    (groups.len() == 4 && groups.iter().all(sound)).then_some(code)
}

/// The cookie that a browser sends from now on.
pub fn cookie_in(headers: &[(String, String)]) -> &str {
    let given = headers.iter().find(|(name, _)| name == "set-cookie");
    given.unwrap().1.split_once(';').unwrap().0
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

/// Sends the bytes, reads what comes back, and gives the port they came from.
/// The server may close before it has read everything, so failures are fine.
/// With `cut`, nothing more comes: what is unfinished was cut off.
pub fn send(address: SocketAddr, bytes: &[u8], cut: bool) -> (u16, String) {
    let mut stream = TcpStream::connect(address).unwrap();
    stream.set_read_timeout(Some(PATIENCE)).unwrap();
    let port = stream.local_addr().unwrap().port();
    let _ = stream.write_all(bytes);
    if cut {
        let _ = stream.shutdown(Shutdown::Write);
    }
    let mut answer = Vec::new();
    let _ = stream.read_to_end(&mut answer);
    (port, String::from_utf8_lossy(&answer).into_owned())
}
