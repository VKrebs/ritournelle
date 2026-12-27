//! The build commands of the repository, run as `cargo xtask …`.

mod tools;

use std::fs;
use std::io::ErrorKind;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

/// Where the browser package is written; emptied by every build.
const PACKAGE: &str = "web/src/core/pkg";

#[derive(Parser)]
struct Arguments {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Build the shared rules, the web page and the server.
    Build,
}

fn main() -> ExitCode {
    let result = match Arguments::parse().command {
        Command::Build => build(),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn build() -> Result<(), String> {
    build_package()?;
    install_packages()?;
    shrink_package()?;
    tools::run("npm", &["--prefix=web", "run", "build"])?;
    tools::run(
        "cargo",
        &[
            "build",
            "--package=ritournelle-server",
            "--release",
            "--target-dir=target",
            "--locked",
        ],
    )
}

/// Compiles the shared rules for browsers, with the JavaScript that loads them.
fn build_package() -> Result<(), String> {
    // First, so that a wrong tool is reported before a long compilation.
    let lock = fs::read_to_string(tools::root().join("Cargo.lock"))
        .map_err(|error| format!("Cargo.lock could not be read: {error}."))?;
    let wanted = tools::locked_version(&lock, "wasm-bindgen")
        .ok_or("Cargo.lock has no version of wasm-bindgen.")?;
    tools::check_bindgen(&wanted, tools::bindgen_version().as_deref())?;

    // The target folder is named, so that the file read below is the one just built.
    tools::run(
        "cargo",
        &[
            "build",
            "--package=ritournelle-core",
            "--profile=wasm",
            "--features=wasm",
            "--target=wasm32-unknown-unknown",
            "--target-dir=target",
            "--locked",
        ],
    )?;

    // Emptied, so that no file of an earlier build stays in the package.
    match fs::remove_dir_all(tools::root().join(PACKAGE)) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            return Err(format!("{PACKAGE} could not be emptied: {error}."));
        }
        _ => {}
    }
    tools::run(
        "wasm-bindgen",
        &[
            "--target=web",
            "--out-dir",
            PACKAGE,
            "target/wasm32-unknown-unknown/wasm/ritournelle_core.wasm",
        ],
    )
}

fn install_packages() -> Result<(), String> {
    let modified = |file: &str| fs::metadata(tools::root().join(file))?.modified();
    let lock = modified("web/package-lock.json")
        .map_err(|error| format!("web/package-lock.json could not be read: {error}."))?;
    // npm writes this file at the end of each install. The folder's own date also
    // changes when other tools write in it.
    let installed = modified("web/node_modules/.package-lock.json").ok();
    if tools::needs_install(installed, lock) {
        tools::run("npm", &["--prefix=web", "ci"])?;
    }
    Ok(())
}

/// Makes the file that browsers download smaller.
fn shrink_package() -> Result<(), String> {
    let file = format!("{PACKAGE}/ritournelle_core_bg.wasm");
    tools::run(
        &tools::web_program("wasm-opt"),
        &[
            &file,
            "--output",
            &file,
            "-Oz",
            "--strip-debug",
            "--strip-producers",
        ],
    )
}
