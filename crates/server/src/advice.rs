//! How the commands that messages name are written, for each kind of
//! installation.
//!
//! In Docker Compose, the owner types them on the host, where the program itself
//! is not. A command that works with the server stopped or running is written
//! with `run`, which works in both cases.

use std::env;

/// The setting by which `compose.yaml` says that it runs the program.
const COMPOSE: &str = "RITOURNELLE_COMPOSE";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Installation {
    Compose,
    Program,
}

/// Ends a sentence with a command that has `<` or `>`, which PowerShell does not
/// pass on as they are. A macro, so that it can be part of a constant text.
macro_rules! on_windows {
    () => {
        ". On Windows, use the form that docs/hosting.md gives"
    };
}

/// The kind of installation that this program runs in.
pub fn installation() -> Installation {
    if env::var_os(COMPOSE).is_some_and(|value| value == "1") {
        Installation::Compose
    } else {
        Installation::Program
    }
}

/// Starts the server.
pub fn start(installation: Installation) -> &'static str {
    match installation {
        Installation::Compose => "docker compose up --detach --wait",
        Installation::Program => "ritournelle serve",
    }
}

/// Lists the safety copies; `delete` and names after it delete some.
pub fn copies(installation: Installation) -> &'static str {
    match installation {
        Installation::Compose => "docker compose run --rm ritournelle copies",
        Installation::Program => "ritournelle copies",
    }
}

/// What to do to put a backup in place of the data.
pub fn restore_over_the_data(installation: Installation) -> &'static str {
    match installation {
        // The backup is on the host, which only a pipe reaches.
        Installation::Compose => concat!(
            "stop the server with `docker compose stop ritournelle`, then run `docker compose \
             run --rm -T ritournelle restore --replace - < <file>`",
            on_windows!()
        ),
        Installation::Program => "stop the server and run `ritournelle restore --replace <file>`",
    }
}

/// What to check when no server answers.
pub fn check_that_the_server_runs(installation: Installation) -> &'static str {
    match installation {
        Installation::Compose => {
            "Check that the server runs: `docker compose up --detach --wait` starts it, and \
             `docker compose logs ritournelle` shows what happened."
        }
        Installation::Program => {
            "Check that `ritournelle serve` runs and that --listen or RITOURNELLE_LISTEN is the \
             same for both."
        }
    }
}

pub fn back_up_to_a_pipe(installation: Installation) -> &'static str {
    match installation {
        Installation::Compose => concat!(
            "as in `docker compose run --rm -T ritournelle backup - > home.backup`",
            on_windows!()
        ),
        Installation::Program => "as in `ritournelle backup - > home.backup`, or name a file",
    }
}

pub fn restore_from_a_pipe(installation: Installation) -> &'static str {
    match installation {
        Installation::Compose => concat!(
            "as in `docker compose run --rm -T ritournelle restore - < home.backup`",
            on_windows!()
        ),
        Installation::Program => "as in `ritournelle restore - < home.backup`, or name a file",
    }
}

/// What to do about a data folder that something else is using.
pub fn stop_the_other(installation: Installation) -> &'static str {
    match installation {
        Installation::Compose => {
            "Stop it first, for the server with `docker compose stop ritournelle`, then try again."
        }
        // How the program was started decides how it is stopped.
        Installation::Program => "Stop it first, then try again.",
    }
}

/// Where the owner finds the data folder.
pub fn data_folder(installation: Installation) -> &'static str {
    match installation {
        // The owner sees no data folder: it is in a volume of Docker.
        Installation::Compose => "in the volume of Ritournelle, not in the current folder",
        Installation::Program => "in the data folder",
    }
}

/// How to keep all of a copy of damaged data, which can be several files.
pub fn keep_every_file(installation: Installation, files: &[String]) -> String {
    let (how, lines): (_, Vec<String>) = match installation {
        Installation::Compose => (
            "Once the server has been started, copy every one of its files here before you \
             delete it, as recent data can be in any of them:",
            files
                .iter()
                .map(|file| format!("docker compose cp ritournelle:/data/{file} ."))
                .collect(),
        ),
        Installation::Program => (
            "Keep every one of its files before you delete it, as recent data can be in any of \
             them:",
            files.to_vec(),
        ),
    };
    format!("{how}\n    {}", lines.join("\n    "))
}

/// Ends a sentence that says where a restore saved what was there.
pub fn saved_as(installation: Installation, name: &str) -> String {
    match installation {
        Installation::Compose => format!(
            "as {name}, {}. Once the server has been started, copy it here with `docker compose \
             cp ritournelle:/data/{name} .`; to see all copies, run `{}`.",
            data_folder(installation),
            copies(installation)
        ),
        Installation::Program => format!("{} as {name}.", data_folder(installation)),
    }
}

#[cfg(test)]
mod tests {
    use super::Installation::{Compose, Program};
    use super::*;

    /// These messages need a terminal, which the tests of the program lack.
    #[test]
    fn the_examples_with_a_pipe_fit_the_installation() {
        assert_eq!(
            back_up_to_a_pipe(Program),
            "as in `ritournelle backup - > home.backup`, or name a file"
        );
        assert_eq!(
            restore_from_a_pipe(Program),
            "as in `ritournelle restore - < home.backup`, or name a file"
        );
        // A file named there would be inside the container.
        assert_eq!(
            back_up_to_a_pipe(Compose),
            "as in `docker compose run --rm -T ritournelle backup - > home.backup`. On Windows, \
             use the form that docs/hosting.md gives"
        );
        assert_eq!(
            restore_from_a_pipe(Compose),
            "as in `docker compose run --rm -T ritournelle restore - < home.backup`. On Windows, \
             use the form that docs/hosting.md gives"
        );
    }
}
