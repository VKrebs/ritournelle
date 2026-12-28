//! Finding and running other programs.

use std::env;
use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::process::Command;
use std::time::SystemTime;

/// The top folder of the repository, so that the commands work from any folder.
pub fn root() -> PathBuf {
    top_folder(
        env::var_os("CARGO_MANIFEST_DIR"),
        env!("CARGO_MANIFEST_DIR"),
    )
}

/// The folder above the one of `xtask`. `cargo run` gives the latter at run time. The
/// compiled value can be out of date: Cargo does not rebuild `xtask` when its folder is
/// renamed, or for another clone that shares the target folder. It is only used when the
/// program is run directly.
fn top_folder(run_time: Option<OsString>, compiled: &str) -> PathBuf {
    let xtask = run_time.map_or_else(|| PathBuf::from(compiled), PathBuf::from);
    xtask.parent().unwrap_or(&xtask).to_path_buf()
}

/// The version of a package in the text of `Cargo.lock`.
pub fn locked_version(lock: &str, name: &str) -> Option<String> {
    let name_line = format!("name = \"{name}\"");
    let mut lines = lock.lines();
    lines.find(|line| *line == name_line)?;
    // Cargo always writes the version on the line after the name.
    let version = lines.next()?.strip_prefix("version = \"")?;
    version.strip_suffix('"').map(str::to_owned)
}

/// The output of `wasm-bindgen --version`, if the program could be run.
pub fn bindgen_version() -> Option<String> {
    let output = command("wasm-bindgen").arg("--version").output().ok()?;
    String::from_utf8(output.stdout).ok()
}

/// The `wasm-bindgen` program only reads files made by the same version of the
/// library, so another version is refused before anything is compiled.
pub fn check_bindgen(wanted: &str, found: Option<&str>) -> Result<(), String> {
    let found = found.and_then(|output| output.split_whitespace().nth(1));
    let problem = match found {
        Some(version) if version == wanted => return Ok(()),
        Some(version) => format!("wasm-bindgen is version {version}, not {wanted}"),
        None => "wasm-bindgen is not installed".to_owned(),
    };
    Err(format!(
        "{problem}; install it with: cargo install --locked wasm-bindgen-cli --version {wanted}"
    ))
}

/// Whether the npm packages are missing, or older than the lock file that lists them.
pub fn needs_install(installed: Option<SystemTime>, lock: SystemTime) -> bool {
    installed.is_none_or(|installed| installed < lock)
}

/// The full path of a program that npm installed for the web page.
pub fn web_program(name: &str) -> String {
    // On Windows npm installs a script beside each program, to be run instead.
    let file = if cfg!(windows) {
        format!("{name}.cmd")
    } else {
        name.to_owned()
    };
    let folder = root().join("web").join("node_modules").join(".bin");
    folder.join(file).to_string_lossy().into_owned()
}

/// Runs a program in the top folder and waits for it to succeed.
pub fn run(program: &str, arguments: &[&str]) -> Result<(), String> {
    let status = command(program)
        .args(arguments)
        .status()
        .map_err(|error| match error.kind() {
            ErrorKind::NotFound => format!("{program} is not installed or not on the PATH."),
            _ => format!("{program} could not be started: {error}."),
        })?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program} failed ({status})."))
    }
}

pub fn command(program: &str) -> Command {
    // On Windows npm is a script, which is only found with its full name.
    let file = match program {
        "npm" if cfg!(windows) => "npm.cmd",
        _ => program,
    };
    let mut command = Command::new(file);
    command.current_dir(root());
    command
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use super::*;

    const LOCK: &str = "[[package]]\nname = \"wasm-bindgen\"\nversion = \"0.2.131\"\n";

    #[test]
    fn reads_a_version_from_the_lock_file() {
        assert_eq!(
            locked_version(LOCK, "wasm-bindgen").as_deref(),
            Some("0.2.131")
        );
        assert_eq!(locked_version(LOCK, "wasm"), None);
    }

    #[test]
    fn accepts_the_matching_tool() {
        assert_eq!(
            check_bindgen("0.2.131", Some("wasm-bindgen 0.2.131")),
            Ok(())
        );
    }

    #[test]
    fn says_how_to_install_a_missing_or_different_tool() {
        for found in [None, Some("wasm-bindgen 0.2.99")] {
            let message = check_bindgen("0.2.131", found).unwrap_err();
            assert!(message.contains("cargo install --locked wasm-bindgen-cli --version 0.2.131"));
        }
    }

    #[test]
    fn names_a_program_that_is_not_installed() {
        let message = run("no-such-program", &[]).unwrap_err();
        assert!(message.contains("no-such-program") && message.contains("not installed"));
    }

    #[test]
    fn installs_when_nothing_is_installed_or_the_lock_file_is_newer() {
        let earlier = SystemTime::UNIX_EPOCH;
        let later = earlier + Duration::from_secs(1);
        assert!(needs_install(None, earlier));
        assert!(needs_install(Some(earlier), later));
        assert!(!needs_install(Some(later), earlier));
    }

    #[test]
    fn takes_the_folder_given_at_run_time_over_the_compiled_one() {
        let run_time = Some(OsString::from("/clone-b/xtask"));
        assert_eq!(
            top_folder(run_time, "/clone-a/xtask"),
            Path::new("/clone-b")
        );
        assert_eq!(top_folder(None, "/clone-a/xtask"), Path::new("/clone-a"));
    }

    #[test]
    fn works_from_any_folder() {
        assert!(root().is_absolute() && root().join("Cargo.lock").is_file());
    }
}
