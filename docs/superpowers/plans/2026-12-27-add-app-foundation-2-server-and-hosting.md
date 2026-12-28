# Server and Hosting Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** One program serves the app, keeps its data safe through upgrades, makes and restores backups, and runs from one small container behind HTTPS.

**Architecture:** `ritournelle serve` answers HTTP with axum and carries the built web page inside the program. One module owns SQLite: it opens the data folder, locks it and upgrades it. Backups are made by SQLite itself and optionally encrypted in the age format. The container holds this one program and nothing else, so every command, including the health check, is part of it.

**Tech Stack:** axum 0.8, tokio 1, rusqlite 0.44 (SQLite built in), age 0.13, rust-embed 8, tower-http 0.7, tracing 0.1, tracing-subscriber 0.3, anyhow 1; tempfile 3 and tower 0.5 for tests; Docker with Compose, Caddy 2.11.

**Spec:** `openspec/changes/add-app-foundation/`: `design.md`, `specs/self-hosting/spec.md`, `specs/privacy/spec.md`, and group 2 of `tasks.md`.

## Global Constraints

- Settings start with `RITOURNELLE_`. The container has one data folder and needs no other service.
- Only `crates/server/src/storage.rs` contains SQL.
- The server makes no outgoing connection.
- The log never holds network addresses, names, user names, or secrets from links, whatever a request contains.
- The browser may load and contact only its own server.
- A released upgrade step is never edited; new ones are added after it.
- Images are built for 64-bit Intel/AMD and 64-bit ARM.
- Everything except the container also works on Windows and macOS. File permissions are set where the system has them.
- Messages of the program are in English, for the person who runs the server. They say what to do next.
- `unsafe_code = "forbid"`; no `unwrap()` outside tests. Errors use `anyhow` in `crates/server`.
- Commits and pull request titles follow Conventional Commits, one line only: no body, no footer, no co-author line.

## Review Focus

1. A server without its web page, because it was compiled before the page was built: it starts, says so in the log, and `/` explains it. (Task 2)
2. The disk is full, or the folder cannot be written, during a backup or an upgrade: the data stays as it was, and no half-written file looks like a good one. (Tasks 1 and 4)
3. A backup that was cut off while being downloaded: restore refuses it and changes nothing. (Task 4)
4. A crash inside a request: the client gets an error, the server goes on, and the log names the place in the code but not the content. (Task 3)
5. Two servers started on the same folder, or a restore under a running server: the second one stops with a clear message. (Tasks 1 and 4)

## Decisions to review

| Decision | Why | Instead of |
|---|---|---|
| The image is empty except for the program | Nothing else to update or attack | A small Linux system in the image |
| `backup -` and `restore -` use a pipe | The image has no shell or copy tool; the file lands directly on the host | Copying files out of the volume |
| The passphrase is read only from `RITOURNELLE_BACKUP_PASSPHRASE` | Other users of a machine can see command arguments | A `--passphrase` option |
| Requests are not logged by default | Nothing to leak, and nothing to delete | An access log without addresses |
| Safety copies before upgrades and restores are kept until the owner deletes them | They are the way back | Deleting them after some time |
| Images are built on every pull request, on both kinds of machine | A broken image is found before the merge. Costs about 6 minutes per run | Only before a release |
| No image is published yet; `docker compose` builds it on the host | There is nothing to use before accounts exist | Publishing from the first day |

## Files

| File | Responsibility |
|---|---|
| `crates/server/src/main.rs` | Commands and settings |
| `crates/server/src/storage.rs` | The data folder: lock, upgrades, consistent copies |
| `crates/server/src/web.rs` | Routes, web page, start and stop |
| `crates/server/src/protection.rs` | Security headers |
| `crates/server/src/log.rs` | What is logged, and how |
| `crates/server/src/backup.rs` | Making and restoring backups |
| `crates/server/src/health.rs` | The `health` command |
| `crates/server/build.rs` | Compiles again when the web page changed |
| `crates/server/tests/{serve,backup}.rs`, `tests/common/mod.rs` | Tests with the real program |
| `web/playwright.config.ts`, `web/e2e/privacy.spec.ts` | Browser tests against the real server |
| `Dockerfile`, `.dockerignore`, `compose.yaml`, `Caddyfile`, `.env.example` | Hosting |
| `xtask/src/image.rs` | Tries an image as a stranger would |
| `.github/workflows/checks.yml` | Builds and tries both images |
| `docs/hosting.md` | Install, HTTPS, back up, restore, upgrade |

---

### Task 1: Data folder with safe upgrades (OpenSpec 2.2)

**Files:**
- Create: `crates/server/src/storage.rs`
- Modify: `Cargo.toml`, `crates/server/Cargo.toml`, `crates/server/src/main.rs`
- Test: in `storage.rs`

**Interfaces:**
- Produces:
  - `const DATABASE: &str = "ritournelle.sqlite"`
  - `Storage::open(folder: &Path) -> anyhow::Result<Storage>`: creates the folder when missing, takes the lock, upgrades. `Storage` is `Send + Sync` and holds the lock until dropped
  - `Storage::is_well(&self) -> bool`: whether the database answers a query
  - `lock(folder: &Path) -> anyhow::Result<File>`: file `ritournelle.lock`
  - `copy_database(source: &Path, target: &Path) -> anyhow::Result<()>`: consistent copy, also while a server writes; refuses an existing target
  - `check_database(file: &Path) -> anyhow::Result<()>`: ours, intact, and not newer than this program
  - `safety_copy_path(folder: &Path, purpose: &str) -> anyhow::Result<PathBuf>`: `<purpose>-<UTC time with milliseconds>.sqlite`

Fixed values: `application_id` 0x5269746F marks a file as ours. `user_version` counts the upgrade steps done. Connections use WAL, `synchronous = NORMAL`, `foreign_keys = ON`, `secure_delete = ON` and a 5-second busy timeout. The first step creates `server (id INTEGER PRIMARY KEY CHECK (id = 1), created_at INTEGER NOT NULL) STRICT` and its single row.

- [ ] **Step 1: Write the failing tests.** `open_with(folder, steps)` is the private form of `open` that takes the list of steps.

```rust
#[test] fn creates_a_data_folder_and_opens_it_again()
// open, drop, open: both Ok, is_well(), user_version == number of steps

#[test] fn an_upgrade_keeps_the_data_and_saves_a_copy_first()
// open_with(1 step), insert a row, open_with(2 steps):
// the row is there; one file before-upgrade-1-*.sqlite passes check_database and has user_version 1

#[test] fn a_new_folder_gets_no_safety_copy()

#[test] fn a_failed_upgrade_changes_nothing_and_names_the_copy()
// second step: a valid CREATE TABLE followed by invalid SQL
// Err contains "before-upgrade-1-"; the original still has user_version 1 and no new table

#[test] fn no_upgrade_starts_when_the_copy_cannot_be_written()
// a folder that cannot be written (Unix), or a copy function that fails: Err, user_version still 1

#[test] fn refuses_data_of_a_newer_version()
// user_version raised to 99: Err contains "newer version"; no file was added

#[test] fn refuses_a_database_that_is_not_ours()

#[test] fn only_one_server_uses_a_folder()
// a second open while the first lives: Err contains "already using"

#[test] fn a_copy_never_replaces_a_file()
// the target exists with content "x": Err, and the content is still "x"

#[cfg(unix)] #[test] fn other_users_cannot_read_the_data()
// folder 0700; database, lock and copies 0600
```

- [ ] **Step 2: See them fail.** Run `cargo test -p ritournelle-server`. Expected: `Storage` is not found.

- [ ] **Step 3: Implement.** All pending steps and the new `user_version` go into one transaction, so they succeed or fail together. `copy_database` first creates the target with `create_new`, then runs `VACUUM INTO`: tried on its own, that command overwrote a file that was not a database. The time in file names comes from SQLite, so no date library is needed.

- [ ] **Step 4: See them pass.** Expected: 10 passed.

- [ ] **Step 5: Commit** `feat(server): add data folder with safe upgrades`

### Task 2: Serve the web page and a health address (OpenSpec 2.1)

**Files:**
- Create: `crates/server/src/{web.rs,health.rs}`, `crates/server/build.rs`, `crates/server/tests/{common/mod.rs,serve.rs}`
- Modify: `crates/server/src/main.rs`, `web/playwright.config.ts`, `CONTRIBUTING.md`

**Interfaces:**
- Consumes: `Storage::open`, `Storage::is_well`
- Produces:
  - `web::router(storage: Arc<Storage>, page: fn(&str) -> Option<Cow<'static, [u8]>>) -> axum::Router`, where `page("index.html")` returns a file of the built page
  - `web::serve(listen: SocketAddr, storage: Storage) -> anyhow::Result<()>`
  - Commands `ritournelle serve` and `ritournelle health`; settings `RITOURNELLE_DATA` (default `data`) and `RITOURNELLE_LISTEN` (default `127.0.0.1:8080`), also as `--data` and `--listen`
  - Standard error holds `Listening on http://<address>` with the real port, also when port 0 was asked
  - For tests: `common::Server::start(folder: &Path) -> Server`, with `address: SocketAddr`, `get(path) -> (u16, headers, body)` and `stop(self) -> (exit code, whole log)`

| Request | Answer |
|---|---|
| `GET /api/health` | 200 `{"status":"ok"}`, or 503 `{"status":"unavailable"}` when the database does not answer |
| Any other `/api/…` | 404 `{"error":"not_found"}`, never the web page |
| `GET` of a file of the page | The file with its type; under `/assets/` with `Cache-Control: public, max-age=31536000, immutable`, elsewhere `no-cache` |
| `GET` of a missing file under `/assets/` | 404 |
| Any other `GET` | `index.html`, since the app has its own addresses |
| Any other method | 405 |

- [ ] **Step 1: Write the failing tests.** In `web.rs`, with a small fake page: one test per row of the table, named after it, and:

```rust
#[tokio::test] async fn a_server_without_its_page_says_so()
// page returns None for everything: GET / is 503, text contains "cargo xtask build"
```

In `tests/serve.rs`, with the real program:

```rust
#[test] fn starts_answers_and_stops_cleanly()
// port 0; GET /api/health is 200; after SIGTERM (Unix) the exit code is 0 within 5 seconds
#[test] fn health_command_succeeds_only_while_the_server_runs()
// also when the server listens on 0.0.0.0
#[test] fn a_second_server_on_the_same_folder_is_refused()
#[test] fn data_is_still_there_after_a_restart()
```

- [ ] **Step 2: See them fail,** each for a missing route or command.

- [ ] **Step 3: Implement.** The page comes from `web/dist` through rust-embed with `allow_missing`, so tests compile on a fresh checkout. `build.rs` asks Cargo to compile again when `web/dist` changes. Database work runs in `spawn_blocking`. `health` speaks HTTP over a plain `TcpStream` with 3-second limits, so no client library is added.

- [ ] **Step 4: Let the browser tests use the real server.** `web/playwright.config.ts` starts `target/release/ritournelle serve` on port 4179 with a new temporary data folder; Vite's preview and `--bypass-lock` go. Correct the guide where it describes this.

- [ ] **Step 5: See everything pass.** Run `cargo xtask check`. Expected: `All checks passed`, and the three existing browser tests now run against the server.

- [ ] **Step 6: Commit** `feat(server): serve the web page and health address`

### Task 3: Protected browser, silent log (OpenSpec 2.5)

**Files:**
- Create: `crates/server/src/{protection.rs,log.rs}`, `web/e2e/privacy.spec.ts`
- Modify: `crates/server/src/{main.rs,web.rs}`
- Test: in both new Rust files, `crates/server/tests/serve.rs`

**Interfaces:**
- Consumes: `web::router`, `common::Server`
- Produces: `protection::headers(router: Router) -> Router`; `log::requests(router: Router) -> Router`; `log::start(filter: &str)`; setting `RITOURNELLE_LOG` (default `info`)

Every answer, errors included, carries:

```
Content-Security-Policy: default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; font-src 'self'; img-src 'self'; connect-src 'self'; manifest-src 'self'; worker-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'
X-Content-Type-Options: nosniff
Referrer-Policy: no-referrer
Cross-Origin-Opener-Policy: same-origin
Permissions-Policy: camera=(), geolocation=(), microphone=()
```

What is logged: starting, upgrading, stopping (`info`); an answer of 500 or more (`warn`); every request (`debug`). A request appears as method, the pattern of its route, status and duration, such as `GET /api/health 200 1ms`. An address that matches no route is `(page)` or `(unknown)`, and a method outside the standard ones is `(other)`.

- [ ] **Step 1: Write the failing tests**

```rust
#[tokio::test] async fn every_answer_is_protected()
// 200, 404, 405, 503 and 500 all carry the five headers with the values above

#[test] fn the_log_holds_nothing_from_a_request()
// RITOURNELLE_LOG=trace; requests with the marker "s3cret-marker" in the path, the query,
// the method, and the headers User-Agent, Referer, Cookie, Authorization and X-Forwarded-For:
// the log contains neither the marker nor "127.0.0.1:" followed by the client's port

#[tokio::test] async fn a_crash_in_a_request_is_contained()
// a route that panics with "s3cret-marker": 500 {"error":"internal"}, the next request works,
// the log contains "src/" and not the marker
```

```ts
test("the page contacts only its own server, and nothing is blocked", …)
// every request host is localhost:4179; no "Content Security Policy" message in the console
test("the browser refuses to contact another server", …)
// inside the page, fetch("https://example.org/") rejects because of connect-src
```

- [ ] **Step 2: See them fail.** Expected: headers missing, the marker found in the log, `fetch` not refused by the policy.

- [ ] **Step 3: Implement.** The headers are the outermost layer, so that errors carry them too. The panic hook prints the place in the code only. Libraries log at `warn` unless `RITOURNELLE_LOG` names them, because they may print request content.

- [ ] **Step 4: See them pass.** Run `cargo xtask check`. Expected: `All checks passed`.

- [ ] **Step 5: Commit** `feat(server): restrict the browser and keep the log silent`

### Task 4: Backup and restore (OpenSpec 2.3)

**Files:**
- Create: `crates/server/src/backup.rs`, `crates/server/tests/backup.rs`
- Modify: `crates/server/src/main.rs`

**Interfaces:**
- Consumes: everything `storage.rs` produces; `common::Server`
- Produces:
  - `backup::create(folder: &Path, output: &mut impl Write, passphrase: Option<&str>) -> anyhow::Result<()>`
  - `backup::restore(folder: &Path, input: &mut impl Read, passphrase: Option<&str>, replace: bool) -> anyhow::Result<()>`
  - Commands `ritournelle backup <FILE>` and `ritournelle restore [--replace] <FILE>`; `-` means standard output or input
  - Setting `RITOURNELLE_BACKUP_PASSPHRASE`; an empty value is an error, not "no passphrase"

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn a_backup_made_during_writes_restores_elsewhere()
// a thread changes two values in one transaction, again and again; in the restored data both are equal
#[test] fn a_protected_backup_shows_nothing_without_its_passphrase()
// starts with "age-encryption.org/v1"; contains neither "SQLite" nor a stored text;
// restore with none or a wrong one: Err, and no data was created; with the right one: Ok
#[test] fn refuses_a_backup_that_was_cut_off()
// first half of a plain and of a protected backup: Err, existing data unchanged
#[test] fn refuses_files_that_are_not_ours()
// a text, an empty file, another SQLite database: "not a Ritournelle backup"
#[test] fn refuses_a_backup_of_a_newer_version()
#[test] fn existing_data_is_replaced_only_on_request_and_saved_first()
// without --replace: Err contains "--replace"; with it: a file before-restore-*.sqlite holds the old data
#[test] fn refuses_to_restore_under_a_running_server()
#[test] fn an_unprotected_copy_never_stays_behind()
// after success and after each failure above, the folder holds only known files
#[test] fn a_failed_backup_leaves_no_file()
// an output that fails after 1000 bytes; the named file is gone
#[test] fn the_program_backs_up_through_a_pipe()
// real program and running server: `backup -` into `restore -` of a new folder; messages go to standard error
#[test] fn an_empty_passphrase_is_refused()
```

- [ ] **Step 2: See them fail.** Expected: the module and the commands do not exist.

- [ ] **Step 3: Implement.** Restore works in this order: take the lock; refuse existing data without `--replace`; write the incoming data to a private temporary file in the data folder; `check_database`; copy the existing data to `before-restore-…`; rename the new file into place and remove the old `-wal` and `-shm`. Temporary files are removed by a guard, also after an error. `backup` without a passphrase says that the file is not protected.

- [ ] **Step 4: See them pass.** Run `cargo xtask check`. Expected: `All checks passed`.

- [ ] **Step 5: Commit** `feat(server): add backup and restore`

### Task 5: Container for both processor types (OpenSpec 2.4)

**Files:**
- Create: `Dockerfile`, `.dockerignore`, `compose.yaml`, `Caddyfile`, `.env.example`, `xtask/src/image.rs`
- Modify: `xtask/src/main.rs`, `.github/workflows/checks.yml`, `.github/main-ruleset.json`, `.github/dependabot.yml`

**Interfaces:**
- Consumes: the commands `serve`, `health`, `backup -`, `restore -`; `cargo xtask build`
- Produces: `cargo xtask check-image <IMAGE>`; the GitHub checks `image (amd64)` and `image (arm64)`

Fixed values: build stage `rust:1.100.1-alpine`; final stage `scratch`; user `10001:10001`; volume `/data`; port 8080; `RITOURNELLE_DATA=/data`, `RITOURNELLE_LISTEN=0.0.0.0:8080`, `SQLITE_TMPDIR=/data`, since the image has no `/tmp`; health check every 30 seconds with `ritournelle health`. In Compose the container is read-only, has no capabilities and cannot gain privileges. Caddy obtains certificates for `DOMAIN`, compresses answers and keeps no access log. `.dockerignore` lists what may enter, not what may not.

- [ ] **Step 1: Write `cargo xtask check-image` first.** It starts the image without any network, read-only and without capabilities, on a new volume, and stops at the first of these that fails:

  1. it is healthy within 10 seconds;
  2. it runs as `10001:10001`;
  3. `backup -` with a passphrase gives a file that starts with `age-encryption.org/v1`;
  4. `restore -` of that file into a second volume works, and a server on it is healthy;
  5. `docker stop` ends it with code 0 within 5 seconds.

  It removes its containers and volumes, also after a failure.

- [ ] **Step 2: See it fail** for an image that does not exist, naming the image.

- [ ] **Step 3: Write the Docker files,** then build and check. Where Docker Hub cannot be reached, build only the final stage from a static program made on the machine; the full build is then proven on GitHub.

- [ ] **Step 4: Extend the workflow** with a job `image` for `ubuntu-latest` (amd64) and `ubuntu-24.04-arm` (arm64): build, `cargo xtask check-image`, then `docker compose up --detach --wait` with `DOMAIN=localhost`, and `https://localhost/` must contain `Ritournelle`. Add both checks to the ruleset file. Dependabot also watches `docker`, and leaves major versions of `@types/node` alone, since they follow the version of Node in use.

- [ ] **Step 5: See both images pass on GitHub.**

- [ ] **Step 6: Commit** `build: add container for amd64 and arm64`

### Task 6: Hosting guide that works from an empty machine (OpenSpec 2.6)

**Files:**
- Create: `docs/hosting.md`
- Modify: `README.md`, `.github/workflows/checks.yml`, `openspec/changes/add-app-foundation/tasks.md`

**Interfaces:**
- Consumes: `compose.yaml`, `.env.example` and all commands

- [ ] **Step 1: Write the guide,** for someone who has used Docker once. Sections: what you need; install; without a public address (a domain with DNS validation, a private network tool, `localhost` for a try); behind a proxy you already have; back up; restore; upgrade, and going back; settings (a table with the default of each); what the server does not do (no usage data, no outgoing connection, no names or addresses in the log). It says which features need HTTPS: passkeys, notifications and use without a connection.

- [ ] **Step 2: Let GitHub follow it.** After the installation in the job `image`, the workflow runs the guide's own commands for backing up, removing the data and restoring, then checks the health address again.

- [ ] **Step 3: Follow it by hand** in a new clone, as far as the machine allows. Correct whatever had to be guessed.

- [ ] **Step 4: Update the README** with a link to the guide and what can be run today. Tick 2.1 to 2.6 only where the verification was really done.

- [ ] **Step 5: Commit** `docs: add hosting guide`

### Task 7: Safety copies and messages that fit Docker (OpenSpec 2.7)

Added after the owner tried the guide: the copies are in a volume that an image without tools cannot show, and the messages name commands that do not exist in Docker.

**Files:**
- Create: `crates/server/src/copies.rs`, `crates/server/src/advice.rs`, `crates/server/tests/copies.rs`
- Modify: `crates/server/src/{main,backup,storage,health}.rs`, `compose.yaml`, `docs/hosting.md`, `.github/workflows/checks.yml`, `openspec/changes/add-app-foundation/tasks.md`

**Interfaces:**
- Produces:
  - `ritournelle copies`: lists the copies on standard output, newest first
  - `ritournelle copies delete <NAME>...`: deletes them, or nothing at all when one name is wrong
  - `copies::list(folder: &Path) -> anyhow::Result<Vec<Copy>>` and `copies::delete(folder: &Path, names: &[String]) -> anyhow::Result<()>`, with `Copy { name: String, size: u64 }`; the date is part of the name
  - `advice.rs`: the one place that knows how commands are written, for each kind of installation
  - Setting `RITOURNELLE_COMPOSE`, set to `1` by `compose.yaml` and by nothing else

A copy is a file directly in the data folder whose name starts with `before-upgrade-` or `before-restore-` and ends with `.sqlite`. The files beside a `…-damaged.sqlite` copy (`-wal`, `-shm`, `-journal`) belong to it: they count in its size and are deleted with it. Neither command needs the lock.

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn lists_copies_with_date_and_size_newest_first()
// the database, its -wal, the lock, *.partial and other files are not listed
#[test] fn a_damaged_copy_is_one_entry_with_its_files()
#[test] fn says_so_when_there_is_no_copy()
#[test] fn deletes_only_the_named_copy_while_the_server_runs()   // real program
#[test] fn refuses_everything_that_is_not_a_copy()
// ritournelle.sqlite, ritournelle.sqlite-wal, ../x, /etc/hosts, a folder and a missing file with a
// good name, "before-restore-x.sqlite/../ritournelle.sqlite", an empty name: nothing is deleted
#[test] fn one_wrong_name_deletes_nothing()
#[test] fn messages_name_docker_compose_commands_only_there()
// after a restore: with RITOURNELLE_COMPOSE=1 "docker compose up --detach --wait" and
// "docker compose cp ritournelle:/data/before-restore-…", never "`ritournelle serve`"; without it the reverse
```

- [ ] **Step 2: See them fail.** Expected: the command `copies` does not exist, the messages name `ritournelle serve`.

- [ ] **Step 3: Implement.** Every message that names a command takes it from `advice.rs`.

- [ ] **Step 4: Shorten the guide.** The section on safety copies uses the new commands and `docker compose cp`, and needs the Caddy image no more. The workflow runs the same lines.

- [ ] **Step 5: See everything pass.** Run `cargo xtask check`. Expected: `All checks passed`.

- [ ] **Step 6: Commit** `feat(server): list and delete safety copies`

### Task 8: Restrict both containers (OpenSpec 2.8)

Added when the owner asked whether the images are hardened: ours is, Caddy beside it is not, and neither has a limit.

**Files:**
- Modify: `compose.yaml`, `crates/server/src/web.rs`, `.github/workflows/checks.yml`, `docs/hosting.md`, `openspec/changes/add-app-foundation/tasks.md`

**Interfaces:**
- Consumes: the Compose trial of the job `image`
- Produces: `ritournelle` and `caddy` both with `read_only`, `cap_drop: [ALL]`, `no-new-privileges`, `mem_limit: 512m`, `pids_limit: 200`; `caddy` also with `cap_add: [NET_BIND_SERVICE]` and an in-memory `/config`

| Decision | Why |
|---|---|
| Caddy keeps `NET_BIND_SERVICE` | Its program file asks for this right, and the system refuses to start it otherwise |
| Caddy stays root inside its container, without root's rights | Existing certificate volumes belong to root; another user could not write them |
| 512 MB each | A protected backup needs 128 MB |
| At most 64 threads for database work, instead of 512 | They stay below the process limit; the database handles one request at a time anyway |
| No processor limit | Some NAS systems refuse to start a container that has one |

- [ ] **Step 1: Write the failing check** in the Compose trial, for each of the two containers: a new file outside its data is refused, the rights of the first process are exactly those above (`CapBnd` in `/proc/1/status`), `NoNewPrivs` is 1, and `docker inspect` shows both limits. Our image has no shell, so its values come from `docker inspect` and from the host's `/proc`.
- [ ] **Step 2: See it fail on GitHub** for Caddy and for the limits.
- [ ] **Step 3: Implement,** with a test in `web.rs` that 200 slow database requests at once are all answered.
- [ ] **Step 4: See it pass on GitHub,** with certificates, backup and restore still working.
- [ ] **Step 5: Commit** `build: restrict both containers`

---

**OpenSpec 1.3, left open by group 1:** the coordinating session pushes the failing tests of Task 1 before their code, checks that GitHub reports the pull request as blocked, then ticks 1.3. The final commit replaces this one, so every commit left on the branch passes.

**Covered later:** the warning for plain HTTP, the link to the source code and the page "What this server knows" are screens, and come with group 3.
