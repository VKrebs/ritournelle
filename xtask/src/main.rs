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

/// Where the browser test finds the rules with the published test values. Its own
/// target folder, so that neither the app nor the server can ever hold them.
const VECTORS: &str = "target/vectors";

/// The built page of the app, which goes into the program.
const PAGE: &str = "web/dist";

/// Where the browser tests find the page through which they reach the keeper. Never in
/// the folder above.
const KEEPER_PAGE: &str = "target/keeper-page";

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
    build_package("wasm", "target", PACKAGE)?;
    install_packages()?;
    shrink_package(&package_file(PACKAGE))?;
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
                // Includes the code of the browser test.
                "--features=vectors",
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
    step("size of the WebAssembly file", || {
        check_size(&package_file(PACKAGE))
    })?;
    step("rules with the published test values", build_vectors)?;
    step("page for the tests of the keeper", build_keeper_page)?;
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

/// The variant of the rules that the browser tests load.
fn build_vectors() -> Result<(), String> {
    let package = format!("{VECTORS}/pkg");
    build_package("vectors", VECTORS, &package)?;
    shrink_package(&package_file(&package))?;
    let script = |package: &str| {
        let file = format!("{package}/ritournelle_core.js");
        fs::read_to_string(tools::root().join(&file))
            .map_err(|error| format!("{file} could not be read: {error}."))
    };
    // Each is something that only a test may call.
    for export in ["check_vectors", "add_a_member"] {
        check_only_in_tests(export, &script(PACKAGE)?, &script(&package)?)?;
    }
    Ok(())
}

/// The page through which the browser tests reach the keeper.
fn build_keeper_page() -> Result<(), String> {
    tools::run("npm", &["--prefix=web", "run", "build:keeper-page"])?;
    check_only_in_tests("keeperForTests", &scripts(PAGE)?, &scripts(KEEPER_PAGE)?)
}

/// Refuses an app that has this name, which shows that the code of the tests is in it.
/// What the tests load must have it, or nothing was proved.
fn check_only_in_tests(name: &str, app: &str, tests: &str) -> Result<(), String> {
    if !tests.contains(name) {
        return Err(format!("what the tests load lacks {name}."));
    }
    if app.contains(name) {
        return Err(format!("the app holds {name}."));
    }
    Ok(())
}

/// All the scripts of a built page, one after the other.
fn scripts(page: &str) -> Result<String, String> {
    let mut all = String::new();
    for folder in [page.to_owned(), format!("{page}/assets")] {
        let read = |error| format!("{folder} could not be read: {error}.");
        for entry in fs::read_dir(tools::root().join(&folder)).map_err(read)? {
            let file = entry.map_err(read)?.path();
            if file.extension().is_some_and(|end| end == "js") {
                all += &fs::read_to_string(file).map_err(read)?;
            }
        }
    }
    Ok(all)
}

fn check_size(file: &str) -> Result<(), String> {
    let size = fs::read(tools::root().join(file))
        .and_then(|content| size::compressed_size(&content))
        .map_err(|error| format!("{file} could not be measured: {error}."))?;
    size::check(size, size::BUDGET)?;
    println!("{size} bytes compressed, budget {} bytes", size::BUDGET);
    Ok(())
}

/// The compiled rules in a browser package.
fn package_file(package: &str) -> String {
    format!("{package}/ritournelle_core_bg.wasm")
}

/// Compiles the shared rules for browsers, with the JavaScript that loads them.
fn build_package(feature: &str, target: &str, package: &str) -> Result<(), String> {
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
            &format!("--features={feature}"),
            "--target=wasm32-unknown-unknown",
            &format!("--target-dir={target}"),
            "--locked",
        ],
    )?;

    // Emptied, so that no file of an earlier build stays in the package.
    match fs::remove_dir_all(tools::root().join(package)) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            return Err(format!("{package} could not be emptied: {error}."));
        }
        _ => {}
    }
    tools::run(
        "wasm-bindgen",
        &[
            "--target=web",
            "--out-dir",
            package,
            &format!("{target}/wasm32-unknown-unknown/wasm/ritournelle_core.wasm"),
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
fn shrink_package(file: &str) -> Result<(), String> {
    tools::run(
        &tools::web_program("wasm-opt"),
        &[
            file,
            "--output",
            file,
            "-Oz",
            "--strip-debug",
            "--strip-producers",
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = "export function version() {}";
    const VARIANT: &str = "export function version() {} export function check_vectors() {}";

    #[test]
    fn refuses_an_app_that_holds_something_made_for_the_tests() {
        let check = |app, tests| check_only_in_tests("check_vectors", app, tests);
        assert_eq!(check(APP, VARIANT), Ok(()));
        assert!(check(VARIANT, VARIANT).is_err());
        // Without the name in what the tests load, the check would prove nothing.
        assert!(check(APP, APP).is_err());
    }

    #[test]
    fn finds_every_script_of_a_built_page() {
        let folder = tools::root().join("target/xtask-scripts");
        fs::create_dir_all(folder.join("assets")).unwrap();
        fs::write(folder.join("service-worker.js"), "first ").unwrap();
        fs::write(folder.join("assets/index-1a.js"), "second ").unwrap();
        fs::write(folder.join("assets/index-1a.css"), "third ").unwrap();
        let found = scripts("target/xtask-scripts").unwrap();
        assert!(found.contains("first ") && found.contains("second "));
        assert!(!found.contains("third"));
        fs::remove_dir_all(folder).unwrap();
    }
}
