# Repository and Build Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** One command builds the shared rules, the server and the web page, and a pull request cannot be merged when a check fails.

**Architecture:** A Rust workspace holds `core` (rules, no input or output), `server` and `xtask` (build commands). `core` is compiled twice: into the server, and to WebAssembly for `web`. The only function so far is `version()`, which proves the whole path; household rules arrive with the changes that need them.

**Tech Stack:** Rust 1.100.1 (edition 2024), clap 4, wasm-bindgen 0.2.131, flate2 1; Node 24, TypeScript 7.1, React 19.3, Vite 8.4, Playwright 1.66, Biome 2.6 (formatting and linting), binaryen 134 (`wasm-opt`).

**Spec:** `openspec/changes/add-app-foundation/`: `design.md`, and group 1 of `tasks.md`. Group 1 delivers no scenario of `specs/` by itself; it makes the later ones testable.

## Global Constraints

- Crates are `ritournelle-core` and `ritournelle-server`, the program is `ritournelle`, settings start with `RITOURNELLE_`.
- `crates/core` has no input or output, no clock and no randomness of its own.
- No domain rule is written in TypeScript.
- License of every package: `AGPL-3.0-only`. No package is published: `publish = false` in Rust, `"private": true` in npm.
- `unsafe_code = "forbid"` in the workspace; `unwrap()` is refused by clippy outside tests.
- Build commands work on Windows, macOS and Linux, so they are written in Rust (`cargo xtask …`), not as shell scripts.
- Exact versions live in lock files, which are committed. Builds use `--locked` and `npm ci`.
- GitHub Actions are pinned to a commit, with the version in a comment.
- Every commit holds a test and the code that makes it pass.

## Review Focus

1. The `wasm-bindgen` program is missing or has another version than the library: the build stops before compiling, and prints the exact command to install the right one. (Task 2)
2. The browser cannot load the WebAssembly file: the page still shows its heading and says that the rules did not load; it is never blank. (Task 3)
3. `core` changed since the last build: the page uses the new version, never a stale one. (Task 3)
4. The build is started from a subfolder: it behaves as from the top folder. (Task 2)
5. A program the build needs, such as `npm`, is not installed: the message names it. (Task 2)

## Files

| File | Responsibility |
|---|---|
| `Cargo.toml`, `rust-toolchain.toml`, `.cargo/config.toml` | Workspace, exact Rust version with the `wasm32-unknown-unknown` target, `cargo xtask` alias |
| `crates/core/src/lib.rs` | Shared rules; now only `version()` |
| `crates/core/src/wasm.rs` | What the browser can call; thin wrappers, no logic |
| `crates/server/src/main.rs` | The `ritournelle` program |
| `xtask/src/main.rs` | The commands `build` and `check` |
| `xtask/src/tools.rs` | Finding and running other programs |
| `xtask/src/size.rs` | Size budget of the WebAssembly file |
| `web/src/core.ts` | The only place in `web` that touches the generated package |
| `web/src/App.tsx`, `web/src/main.tsx` | First page |
| `web/e2e/core.spec.ts` | Browser tests |
| `.github/workflows/checks.yml` | Runs `cargo xtask check` on every pull request |
| `CONTRIBUTING.md` | What goes where, how to build, tests first |

---

### Task 1: Workspace, shared crate and server program (OpenSpec 1.1, first half)

**Files:**
- Create: `Cargo.toml`, `rust-toolchain.toml`, `crates/core/{Cargo.toml,src/lib.rs}`, `crates/server/{Cargo.toml,src/main.rs}`
- Test: `crates/core/src/lib.rs`, `crates/server/tests/version.rs`

**Interfaces:**
- Produces: `ritournelle_core::version() -> &'static str`; the program `ritournelle --version`, which prints `ritournelle <version>`

- [ ] **Step 1: Create the manifests and empty crates.** The version `0.1.0` is written once, in `[workspace.package]`. `rust-toolchain.toml`: channel `1.100.1`, components `clippy` and `rustfmt`, target `wasm32-unknown-unknown`.

- [ ] **Step 2: Write the failing tests**

```rust
// crates/core/src/lib.rs
#[test]
fn version_is_the_one_of_the_workspace() {
    assert_eq!(version(), "0.1.0");
}

// crates/server/tests/version.rs
#[test]
fn program_tells_the_version_of_the_shared_rules() {
    let output = Command::new(env!("CARGO_BIN_EXE_ritournelle")).arg("--version").output().unwrap();
    assert!(output.status.success());
    let expected = format!("ritournelle {}\n", ritournelle_core::version());
    assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
}
```

- [ ] **Step 3: See them fail.** Run `cargo test --workspace`. Expected: `cannot find function version`. Add an empty-string `version()`, run again, and see both assertions fail.

- [ ] **Step 4: Implement** `pub fn version() -> &'static str` from `CARGO_PKG_VERSION`, and the clap command of the server with `version = ritournelle_core::version()`.

- [ ] **Step 5: See them pass.** Run `cargo test --workspace`. Expected: 2 passed.

- [ ] **Step 6: Commit** `Add the shared crate and the server program`

### Task 2: `core` as WebAssembly (OpenSpec 1.2, first half)

**Files:**
- Create: `crates/core/src/wasm.rs`, `.cargo/config.toml`, `xtask/{Cargo.toml,src/main.rs,src/tools.rs}`
- Modify: `Cargo.toml`, `crates/core/Cargo.toml`, `crates/core/src/lib.rs`
- Test: `xtask/src/tools.rs`

**Interfaces:**
- Consumes: `ritournelle_core::version()`
- Produces: `cargo xtask build`, which so far writes the package `web/src/core/pkg/` with `ritournelle_core.js`, `.d.ts` and `ritournelle_core_bg.wasm`, exporting `version(): string` and the default `init()`. In `tools.rs`:
  - `root() -> PathBuf`: top folder of the repository, from `CARGO_MANIFEST_DIR`
  - `locked_version(lock: &str, name: &str) -> Option<String>`: version of a package in the text of `Cargo.lock`
  - `check_bindgen(wanted: &str, found: Option<&str>) -> Result<(), String>`: `found` is the output of `wasm-bindgen --version`
  - `run(program: &str, arguments: &[&str]) -> Result<(), String>`: runs in `root()`; on Windows, `npm` is started as `npm.cmd`

- [ ] **Step 1: Write the failing tests**

```rust
const LOCK: &str = "[[package]]\nname = \"wasm-bindgen\"\nversion = \"0.2.131\"\n";

#[test]
fn reads_a_version_from_the_lock_file() {
    assert_eq!(locked_version(LOCK, "wasm-bindgen").as_deref(), Some("0.2.131"));
    assert_eq!(locked_version(LOCK, "wasm"), None);
}

#[test]
fn accepts_the_matching_tool() {
    assert_eq!(check_bindgen("0.2.131", Some("wasm-bindgen 0.2.131")), Ok(()));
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
fn works_from_any_folder() {
    assert!(root().is_absolute() && root().join("Cargo.lock").is_file());
}
```

- [ ] **Step 2: See them fail.** Run `cargo test -p xtask`. Expected: the four functions are not found.

- [ ] **Step 3: Implement** the four functions, then `wasm.rs` behind the feature `wasm`: `#[wasm_bindgen] pub fn version() -> String`. Add the profile `wasm`: inherits `release`, `opt-level = "z"`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = "none"` (wasm-bindgen reads a section that stripping removes).

- [ ] **Step 4: Implement `cargo xtask build`,** in this order: check `wasm-bindgen`; compile `ritournelle-core` with `--profile wasm --features wasm --target wasm32-unknown-unknown --locked`; empty `web/src/core/pkg` and fill it with `wasm-bindgen --target web`.

- [ ] **Step 5: See it work.** Run `cargo test --workspace`; expected: all pass. Run `cargo xtask build` from `crates/core`; expected: `web/src/core/pkg/ritournelle_core_bg.wasm` exists at the top folder.

- [ ] **Step 6: Commit** `Compile the shared crate for browsers`

### Task 3: First web page, and one command for everything (OpenSpec 1.1 and 1.2, second halves)

**Files:**
- Create: `web/{package.json,package-lock.json,tsconfig.json,vite.config.ts,playwright.config.ts,biome.json,index.html}`, `web/src/{main.tsx,App.tsx,core.ts}`, `web/e2e/core.spec.ts`
- Modify: `xtask/src/main.rs`

**Interfaces:**
- Consumes: the package `web/src/core/pkg/` and `run` from Task 2; `ritournelle --version` from Task 1
- Produces: `web/src/core.ts` with `type Core = { version(): string }` and `loadCore(): Promise<Core>`, which loads once and rejects on failure; the built page in `web/dist/`; the server in `target/release/ritournelle`. The npm commands are `build`, `lint` and `e2e`

- [ ] **Step 1: Set up `web`** with TypeScript in strict mode, and Playwright starting `vite preview` on port 4179. `CHROME_PATH`, when set, selects an installed browser.

- [ ] **Step 2: Write the failing tests**

```ts
const program = join(top, "target", "release", process.platform === "win32" ? "ritournelle.exe" : "ritournelle");

test("the browser gives the same version as the server program", async ({ page }) => {
  const native = execFileSync(program, ["--version"], { encoding: "utf8" }).trim();
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ritournelle");
  await expect(page.getByTestId("core-version")).toHaveText(native.replace("ritournelle ", ""));
});

test("the page is not blank when the shared rules cannot load", async ({ page }) => {
  await page.route("**/*.wasm", (route) => route.abort());
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ritournelle");
  await expect(page.getByTestId("core-version")).toHaveText("unavailable");
});
```

- [ ] **Step 3: See them fail** with an empty `App`: run `npm --prefix web run build`, then `npm --prefix web run e2e`. Expected: no heading found.

- [ ] **Step 4: Implement** `loadCore` and `App`. The version shows `…` while loading. English text is written directly for now; group 4 moves it to translation files.

- [ ] **Step 5: Complete `cargo xtask build`:** after Task 2's steps, run `npm ci` when `web/node_modules` is missing or older than `package-lock.json`, `wasm-opt -Oz` on the package, the web build, and `cargo build --release --locked -p ritournelle-server`.

- [ ] **Step 6: See them pass.** Run `cargo xtask build`, then the browser tests. Expected: 2 passed.

- [ ] **Step 7: Prove that nothing stale is used.** Change the workspace version to `0.1.1` without committing, build, and run the browser tests. Expected: 2 passed, and the page shows `0.1.1`. Undo the change and build again.

- [ ] **Step 8: Commit** `Show the shared crate's version on a first page`

### Task 4: Checks that block a merge (OpenSpec 1.3)

**Files:**
- Create: `xtask/src/size.rs`, `.github/workflows/checks.yml`
- Modify: `xtask/src/main.rs`, `.github/main-ruleset.json`

**Interfaces:**
- Consumes: `cargo xtask build` from Task 3
- Produces: `cargo xtask check`; in `size.rs`, `const BUDGET: u64 = 150_000` (bytes, compressed with gzip) and `check(size: u64, budget: u64) -> Result<(), String>`; the GitHub check named `checks`

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn refuses_a_file_over_budget_and_tells_both_numbers() {
    assert_eq!(check(150_000, 150_000), Ok(()));
    let message = check(150_001, 150_000).unwrap_err();
    assert!(message.contains("150001") && message.contains("150000"));
}
```

- [ ] **Step 2: See it fail.** Run `cargo test -p xtask`. Expected: `check` is not found.

- [ ] **Step 3: Implement `size::check`, then `cargo xtask check`,** which stops at the first failure, in this order: `cargo fmt --check`; `cargo clippy --locked --workspace --all-targets -- -D warnings`; `cargo test --locked --workspace`; `cargo xtask build`; `size::check` on the compressed WebAssembly file; `biome ci`; the browser tests. Run it. Expected: every check passes.

- [ ] **Step 4: Add the workflow,** with the job `checks` on `ubuntu-latest`: checkout, Node 24, the Rust version of `rust-toolchain.toml`, `wasm-bindgen-cli` at the version of `Cargo.lock` (kept with `actions/cache` between runs), `npx playwright install --with-deps chromium`, `cargo xtask check`. Permissions: `contents: read`. Add `checks` beside `specs` in the ruleset file, and on GitHub once the workflow has run.

- [ ] **Step 5: Prove that each check blocks.** On a branch `prove-checks`, open a draft pull request and push these four commits one after the other, each undoing the one before. For each, record the failed step and that GitHub reports the pull request as blocked.

| Break | Expected failure |
|---|---|
| Bad indentation in `crates/core/src/lib.rs` | `cargo fmt --check` |
| `Some(1).unwrap();` in `crates/server/src/main.rs` | clippy, `unwrap_used` |
| `version()` returns `"0"` | `version_is_the_one_of_the_workspace` |
| `BUDGET` set to `1` | size check |

Close the pull request without merging and delete the branch. Put the four results in the description of this group's pull request.

- [ ] **Step 6: Commit** `Check formatting, linting, tests and size on every pull request`

### Task 5: Contributor guide that works on a new checkout (OpenSpec 1.4)

**Files:**
- Create: `CONTRIBUTING.md`
- Modify: `README.md`, `openspec/changes/add-app-foundation/tasks.md`

**Interfaces:**
- Consumes: `cargo xtask build` and `cargo xtask check`

- [ ] **Step 1: Write the guide.** Sections: what goes where (a table with what `core`, `server`, `web` and `openspec` hold and never hold); set up; build and check; how a change is made (a link to the README, tests first, and what is excepted: configuration and purely visual styling); rules of the project (texts only in translation files, tell the truth on "What this server knows", never edit a released data upgrade).

- [ ] **Step 2: Follow it literally.** Clone the branch into an empty folder and run every command of the guide as written, in order. Expected: `All checks passed`. Correct the guide until nothing has to be guessed.

- [ ] **Step 3: Check the licenses.** Run `cargo metadata --no-deps --format-version 1` and read `web/package.json`. Expected: `AGPL-3.0-only` for every package, and `LICENSE` holds the AGPL text.

- [ ] **Step 4: Update the README** (application code now exists; link to the guide), and tick 1.1 to 1.4 only where the verification was really done.

- [ ] **Step 5: Commit** `Explain how to contribute`

---

Building the release for ARM and trying it on Windows are not part of this group: images for both processor types come with OpenSpec task 2.4.
