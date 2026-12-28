//! The build commands of the repository, run as `cargo xtask …`.

mod image;
mod size;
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
    /// Run every check that a pull request must pass.
    Check,
    /// Try a container image that was built before.
    CheckImage {
        /// The name of the image, such as `ritournelle`.
        image: String,
    },
}

fn main() -> ExitCode {
    let result = match Arguments::parse().command {
        Command::Build => build(),
        Command::Check => check(),
        Command::CheckImage { image } => image::check(&image),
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

/// Stops at the first failure. The quickest checks come first, to fail early.
fn check() -> Result<(), String> {
    step("cargo fmt --check", || {
        tools::run("cargo", &["fmt", "--check"])
    })?;
    step("cargo clippy", || {
        tools::run(
            "cargo",
            &[
                "clippy",
                "--locked",
                "--workspace",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ],
        )
    })?;
    // The code for browsers is behind a feature, so the run above never sees it.
    step("cargo clippy, browser code", || {
        tools::run(
            "cargo",
            &[
                "clippy",
                "--locked",
                "--package=ritournelle-core",
                "--features=wasm",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ],
        )
    })?;
    step("cargo test", || {
        tools::run("cargo", &["test", "--locked", "--workspace"])
    })?;
    // Before the checks of the web page, which need the package and `npm ci`.
    step("cargo xtask build", build)?;
    step("size of the WebAssembly file", check_size)?;
    step("biome ci and the texts", || {
        tools::run("npm", &["--prefix=web", "run", "lint"])
    })?;
    step("unit tests of the web page", || {
        tools::run("npm", &["--prefix=web", "run", "test"])
    })?;
    step("browser tests", || {
        tools::run("npm", &["--prefix=web", "run", "e2e"])
    })?;
    println!("All checks passed");
    Ok(())
}

/// Runs one check under its name, so that a failure is easy to find in a long log.
fn step(name: &str, check: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    println!("Check: {name}");
    check().map_err(|message| format!("Check failed: {name}: {message}"))
}

fn check_size() -> Result<(), String> {
    let file = package_file();
    let size = fs::read(tools::root().join(&file))
        .and_then(|content| size::compressed_size(&content))
        .map_err(|error| format!("{file} could not be measured: {error}."))?;
    size::check(size, size::BUDGET)?;
    println!("{size} bytes compressed, budget {} bytes", size::BUDGET);
    Ok(())
}

/// The compiled rules in the browser package.
fn package_file() -> String {
    format!("{PACKAGE}/ritournelle_core_bg.wasm")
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
    let file = package_file();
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
