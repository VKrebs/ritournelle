//! Tries a container image as a stranger would, with nothing but `docker`.

use std::io::Write;
use std::process::{self, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::{step, tools};

const HEALTHY_WITHIN: Duration = Duration::from_secs(10);
const STOPPED_WITHIN: Duration = Duration::from_secs(5);

/// The user and group that the server must run as.
const ID: &str = "10001";

/// How every file in the age format begins.
const PROTECTED: &[u8] = b"age-encryption.org/v1";

/// The setting for backups, with a passphrase that protects nothing of value.
const PASSPHRASE: &str = "RITOURNELLE_BACKUP_PASSPHRASE=only-for-this-check";

/// Every container gets no network, a read-only file system and no capabilities,
/// so that an image which needs one of them fails here. Nothing is downloaded:
/// only the image that is already there is tried.
const LOCKED_DOWN: [&str; 4] = [
    "--pull=never",
    "--network=none",
    "--read-only",
    "--cap-drop=ALL",
];

/// Stops at the first failure, with the logs of the servers. What it created is
/// removed in either case.
pub fn check(image: &str) -> Result<(), String> {
    let trial = Trial::new(image);
    let result = trial.run();
    match &result {
        Ok(()) => println!("The image passed all checks"),
        Err(_) => trial.print_logs(),
    }
    result
}

/// The containers and volumes of one run, removed when dropped.
struct Trial<'a> {
    image: &'a str,
    server: String,
    restore: String,
    restored_server: String,
    data: String,
    restored_data: String,
}

impl<'a> Trial<'a> {
    fn new(image: &'a str) -> Self {
        // Named after this process, so that two runs do not disturb each other.
        let name = |part| format!("ritournelle-check-{}-{part}", process::id());
        Trial {
            image,
            server: name("server"),
            restore: name("restore"),
            restored_server: name("restored-server"),
            data: name("data"),
            restored_data: name("restored-data"),
        }
    }

    fn run(&self) -> Result<(), String> {
        step("healthy within 10 seconds", || {
            self.start(&self.server, &self.data)
        })?;
        step("runs as 10001:10001", || {
            check_user(&text(&["top", &self.server, "-o", "pid,uid,gid"])?)
        })?;
        let mut backup = Vec::new();
        step("protected backup", || {
            backup = docker(&[
                "exec",
                "--env",
                PASSPHRASE,
                &self.server,
                "ritournelle",
                "backup",
                "-",
            ])?;
            check_protected(&backup)
        })?;
        step("restore into a new volume", || {
            self.restore(&backup)?;
            self.start(&self.restored_server, &self.restored_data)
        })?;
        step("stops cleanly within 5 seconds", || self.stop(&self.server))
    }

    /// Starts a server on a volume and waits until its health check passes.
    fn start(&self, container: &str, volume: &str) -> Result<(), String> {
        let mount = format!("{volume}:/data");
        let mut arguments = vec!["run", "--detach", "--name", container, "--volume", &mount];
        arguments.extend(LOCKED_DOWN);
        arguments.push(self.image);
        docker(&arguments)?;

        let started = Instant::now();
        let format = "{{.State.Status}} \
                      {{if .State.Health}}{{.State.Health.Status}}{{else}}none{{end}}";
        loop {
            match health(&text(&["inspect", "--format", format, container])?) {
                Health::Healthy => return Ok(()),
                Health::Stopped => return Err(format!("{} stopped by itself.", self.image)),
                Health::NoCheck => return Err(format!("{} has no health check.", self.image)),
                Health::NotYet if started.elapsed() < HEALTHY_WITHIN => {
                    thread::sleep(Duration::from_millis(200));
                }
                Health::NotYet => {
                    // What the health check printed is not in the log of the container.
                    let format = "{{$last := \"\"}}\
                        {{range .State.Health.Log}}{{$last = .Output}}{{end}}{{$last}}";
                    let answer = text(&["inspect", "--format", format, container])?;
                    return Err(format!(
                        "{} is not healthy after {} seconds. Its health check said: {}",
                        self.image,
                        HEALTHY_WITHIN.as_secs(),
                        answer.trim()
                    ));
                }
            }
        }
    }

    fn restore(&self, backup: &[u8]) -> Result<(), String> {
        let mount = format!("{}:/data", self.restored_data);
        let mut arguments = vec!["run", "--rm", "--interactive", "--name", &self.restore];
        arguments.extend(["--volume", &mount, "--env", PASSPHRASE]);
        arguments.extend(LOCKED_DOWN);
        arguments.extend([self.image, "restore", "-"]);
        docker_with_input(&arguments, backup).map(drop)
    }

    fn stop(&self, container: &str) -> Result<(), String> {
        let asked = Instant::now();
        // Longer than allowed, so that a program which ignores the signal shows as slow.
        docker(&["stop", "-t", "10", container])?;
        let took = asked.elapsed();
        let code = text(&["inspect", "--format", "{{.State.ExitCode}}", container])?;
        check_stop(took, &code)
    }

    fn print_logs(&self) {
        for container in [&self.server, &self.restored_server] {
            // A server that was never started has no log, which is no news.
            let output = tools::command("docker").args(["logs", container]).output();
            if let Ok(output) = output
                && output.status.success()
            {
                println!("Log of {container}:");
                print!("{}", String::from_utf8_lossy(&output.stdout));
                print!("{}", String::from_utf8_lossy(&output.stderr));
            }
        }
    }
}

impl Drop for Trial<'_> {
    fn drop(&mut self) {
        let containers = [&self.server, &self.restore, &self.restored_server];
        let mut arguments = vec!["rm", "--force", "--volumes"];
        arguments.extend(containers.map(String::as_str));
        let containers_removed = docker(&arguments);
        let volumes_removed = docker(&["volume", "rm", "--force", &self.data, &self.restored_data]);
        for message in [containers_removed, volumes_removed]
            .into_iter()
            .filter_map(Result::err)
        {
            eprintln!("{message}");
        }
    }
}

/// Runs a `docker` command and gives what it printed.
fn docker(arguments: &[&str]) -> Result<Vec<u8>, String> {
    docker_with_input(arguments, &[])
}

fn docker_with_input(arguments: &[&str], input: &[u8]) -> Result<Vec<u8>, String> {
    let cannot = |error| format!("docker could not be run: {error}.");
    let mut child = tools::command("docker")
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(cannot)?;
    if let Some(mut stdin) = child.stdin.take() {
        // Fails when the program ends before it has read everything, and then
        // its own message, below, says why.
        let _ = stdin.write_all(input);
    }
    let output = child.wait_with_output().map_err(cannot)?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(format!(
            "docker {} failed: {}",
            arguments.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

fn text(arguments: &[&str]) -> Result<String, String> {
    docker(arguments).map(|output| String::from_utf8_lossy(&output).into_owned())
}

#[derive(Debug, PartialEq)]
enum Health {
    Healthy,
    NotYet,
    Stopped,
    NoCheck,
}

/// Reads the state of a container and of its health check, as `running healthy`.
fn health(state: &str) -> Health {
    match state.split_whitespace().collect::<Vec<_>>()[..] {
        ["running", "healthy"] => Health::Healthy,
        ["running", "none"] => Health::NoCheck,
        ["running" | "created", _] => Health::NotYet,
        _ => Health::Stopped,
    }
}

/// Reads the output of `docker top` with the columns for process, user and group.
fn check_user(processes: &str) -> Result<(), String> {
    // The first line names the columns.
    let mut found = processes.lines().skip(1).peekable();
    let ours =
        found.peek().is_some() && found.all(|line| line.split_whitespace().skip(1).eq([ID, ID]));
    if ours {
        Ok(())
    } else {
        Err(format!(
            "The server does not run as {ID}:{ID}. Its processes are:\n{processes}"
        ))
    }
}

fn check_protected(backup: &[u8]) -> Result<(), String> {
    if backup.starts_with(PROTECTED) {
        Ok(())
    } else {
        Err("The backup is not protected with the passphrase.".to_owned())
    }
}

fn check_stop(took: Duration, exit_code: &str) -> Result<(), String> {
    let exit_code = exit_code.trim();
    if took <= STOPPED_WITHIN && exit_code == "0" {
        Ok(())
    } else {
        Err(format!(
            "The server took {:.1} seconds to stop and ended with code {exit_code}.",
            took.as_secs_f32()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_state_of_a_container() {
        for (state, expected) in [
            ("running healthy\n", Health::Healthy),
            ("running starting\n", Health::NotYet),
            ("running unhealthy\n", Health::NotYet),
            ("exited unhealthy\n", Health::Stopped),
            ("exited none\n", Health::Stopped),
            ("running none\n", Health::NoCheck),
        ] {
            assert_eq!(health(state), expected, "{state}");
        }
    }

    #[test]
    fn accepts_only_processes_of_the_expected_user_and_group() {
        assert_eq!(check_user("PID UID GID\n7 10001 10001\n"), Ok(()));
        for processes in [
            "PID UID GID\n7 0 0\n",
            "PID UID GID\n7 10001 0\n",
            "PID UID GID\n7 10001 10001\n8 0 0\n",
            "PID UID GID\n",
        ] {
            assert!(check_user(processes).is_err(), "{processes}");
        }
    }

    #[test]
    fn accepts_only_a_backup_that_is_protected() {
        assert_eq!(check_protected(b"age-encryption.org/v1\n..."), Ok(()));
        for backup in [&b""[..], b"SQLite format 3\0"] {
            assert!(check_protected(backup).is_err());
        }
    }

    #[test]
    fn accepts_only_a_quick_and_clean_stop() {
        let quick = Duration::from_secs(1);
        assert_eq!(check_stop(quick, "0\n"), Ok(()));
        assert!(check_stop(quick, "143\n").unwrap_err().contains("143"));
        assert!(check_stop(Duration::from_secs(6), "0\n").is_err());
    }
}
