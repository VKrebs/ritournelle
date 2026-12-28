# Members and Permissions Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ritournelle knows households, members, accounts and invitations, and one function decides who may do what. No request can reach another household. Nothing changes on the screen yet, and nobody can sign in before group 3.

**Architecture:** The rules are plain functions in `crates/core`, which devices and the server share. The server keeps only what it may know: random identifiers, roles, accounts and invitations. Names, absences and the time zone exist in `core` alone until group 2 can seal them. Every address that needs a member is declared in one table, from which both the router and the isolation test are made.

**Tech Stack:** Rust, axum 0.8, SQLite. New: `serde` and `serde_json` in the server. The page needs nothing new.

**Spec:** `openspec/changes/add-households/`: `design.md`, `specs/household-membership/spec.md`, and group 1 of `tasks.md`.

## Global Constraints

- Version 1 holds one household per server, and stores and checks data as if there could be several.
- The server never receives a name, a colour, an absence or a time zone in readable form. This group has no address that would take one.
- `core` has no input or output, no clock and no randomness of its own.
- All SQL is in the storage module. A step in `STEPS` that is on `main` is never edited: the owner has already run it.
- What a request contains is never logged.
- Tests fail first, and are fast: no waiting, no real time.
- Commits and pull request titles follow Conventional Commits, one line only: no body, no footer, no co-author line.

## Review Focus

1. Two managers take the role from each other at the same moment: one of them stays manager. (Task 2)
2. A manager loses the role while their page is open: their next request is refused, whatever the page still believes. (Task 3)
3. A member is removed: their user name is in no file of the data folder any more, SQLite's `-wal` included. Safety copies and backups made earlier still hold it. (Task 2)
4. A new address is added later without a thought for isolation: a test fails. (Task 3)
5. A device does not know the household's time zone, because its list is older: the app opens and shows the device's own day. (Task 5)

## Decisions to review

| Decision | Why | Instead of |
|---|---|---|
| A manager may correct the name and colour of a member without a login | Nobody else could. Added to the requirements | Only one's own, for everybody |
| Removing a member cancels the open invitations that they created | A removed manager could otherwise come back with a link they kept. Added to the requirements | Letting them expire after 7 days |
| Taking a manager's role away leaves their invitations valid | They are still trusted, and any manager can cancel them | Cancelling them too |
| Used, cancelled and expired invitations are deleted | The server keeps no history of who invited whom | Marking them |
| A removed member's row is deleted on the server. What they did stays, in content that the server cannot read | The server needs no list of former members | Marking them as gone |
| Being away is a yes or no, without dates | The requirement says until marked as back | A period to plan |
| Adding a member and creating an invitation get their address in group 2 | Both carry something sealed, which does not exist yet | Addresses that would change at once |
| The page finds the household's day with the browser's list of time zones | Every browser has one and keeps it current; it would be the largest part of our own download | A list in `core` |

## Files

| File | Responsibility |
|---|---|
| `crates/core/src/id.rs` | A random identifier and how it is written |
| `crates/core/src/permission.rs` | Who may do what |
| `crates/core/src/household.rs` | The household as a device sees it, and what a change does to it |
| `crates/server/src/storage/households.rs` | Queries about households, members, accounts and invitations |
| `crates/server/src/api.rs` | The table of addresses for members, and their answers |
| `web/src/day.ts` | A day as year, month and day, in a given time zone |

---

### Task 1: Who may do what (OpenSpec 1.2)

**Files:**
- Create: `crates/core/src/{id,permission}.rs`
- Modify: `crates/core/src/lib.rs`, `CONTRIBUTING.md` (the server holds no household rule *of its own*)

**Interfaces:**
- Produces:
  - `Id`, 16 bytes: `from_bytes([u8; 16])`, `as_bytes()`, `Display` as 32 lowercase hexadecimal characters, and `FromStr`, which accepts only that form
  - `enum Role { Member, Manager }`
  - `struct Person { id: Id, role: Role, login: bool }`, a present member
  - `enum Action { ChangeTimeZone, AddMember, Invite { to: Option<Id> }, SeeInvitations, CancelInvitation, ChangeProfile { of: Id }, SetAway { of: Id }, ChangeRole { of: Id, to: Role }, Remove { of: Id }, DeleteOwnAccount }`
  - `enum Refusal { NotAMember, NotAManager, UnknownMember, NoLogin, HasLogin, LastManager }`
  - `may(by: Id, action: &Action, members: &[Person]) -> Result<(), Refusal>`

| Action | Member | Manager | Refused for a manager when |
|---|---|---|---|
| Change the time zone, add a member, see or cancel invitations | no | yes | |
| Invite | no | yes | the member it is for has a login |
| Change a name and colour | own | own, and of members without a login | the other has a login (`HasLogin`) |
| Mark away or back | own | everyone | |
| Change a role | no | yes | the member has no login; it takes the role from the last manager |
| Remove | no | yes | it is the last manager |
| Delete own account | yes | yes | they are the last manager and other members remain |

The checks run in this order, so that a refusal reveals nothing: the caller is a member, the caller's role, the target exists, its state. Giving someone the role that they already have is allowed.

- [ ] **Step 1: Write the failing tests.** One table with a row for every action, for a member and for a manager, on oneself, on another with a login, on another without, and on an unknown identifier. A `match` without `_` over `Action` makes a new action fail to compile until it has rows. Then:

```rust
fn the_last_manager_keeps_the_role_and_stays()
// one manager, two members: ChangeRole to Member, Remove and DeleteOwnAccount give LastManager
fn with_two_managers_either_can_go()
fn the_only_member_may_delete_their_account()
fn someone_who_is_not_a_member_may_do_nothing()      // every action: NotAMember
fn a_member_learns_nothing_about_an_unknown_identifier()
// Remove, ChangeRole and Invite by a member: NotAManager, for a known and an unknown one
fn an_identifier_reads_back_as_written()
fn an_identifier_is_refused_in_any_other_form()       // uppercase, 31, 33, "+", spaces, empty
```

- [ ] **Step 2: See them fail.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: See everything pass**, with `cargo xtask check`.
- [ ] **Step 5: Commit** `feat(core): add household permissions`

### Task 2: Households in storage (OpenSpec 1.1)

**Files:**
- Create: `crates/server/src/storage/households.rs`
- Modify: `crates/server/src/storage.rs` (a second step in `STEPS`, and the module)

**Interfaces:**
- Consumes: `Id`, `Role`, `Person`, `Action`, `Refusal`, `may`
- Produces:
  - `struct Caller { household: Id, member: Id }`
  - `struct Invitation { id: Id, member: Option<Id>, expires_at: i64 }`
  - `enum Denied { Refused(Refusal), NotFound, Failed(anyhow::Error) }`
  - on `Storage`: `members(&self, &Caller) -> Result<Vec<Person>, Denied>`, `change_role(&self, &Caller, of: Id, to: Role) -> Result<(), Denied>`, `remove_member(&self, &Caller, of: Id) -> Result<(), Denied>`, `invitations(&self, &Caller, now: i64) -> Result<Vec<Invitation>, Denied>`, `cancel_invitation(&self, &Caller, Id) -> Result<(), Denied>`
  - for tests only: `add_test_household(&self, …)`, with members, accounts and invitations as the test names them

| Table | Columns |
|---|---|
| `household` | `id`, `created_at` |
| `account` | `id`, `user_name` (unique), `created_at` |
| `member` | `household_id`, `id`, `account_id` (unique, or none), `manager` |
| `invitation` | `household_id`, `id`, `member_id` (or none), `invited_by`, `proof` (32 bytes, unique), `created_at`, `expires_at` |

The tables are `STRICT`. `member` and `invitation` have the household and the identifier as their key, and refer to members by both. So the database itself refuses a link into another household, and an identifier that another household uses reveals nothing. A check keeps the role of manager to members with an account.

Each function reads the present members, asks `may` and writes, all in one transaction. The caller's role comes from the database each time, never from the request. `UnknownMember` and `NotAMember` become `NotFound`.

- [ ] **Step 1: Write the failing tests**

```rust
fn an_empty_server_from_the_first_version_is_upgraded()
// open with STEPS[..1], then as it is now: version 2, `created_at` of the server unchanged, and
// one copy "before-upgrade-1-…"
fn a_backup_from_the_first_version_can_be_restored()
fn a_member_cannot_be_linked_to_another_household()    // written with SQL: refused by the database
fn removing_a_member_deletes_their_account_and_invitations()
// those that they created and those for them; the others stay
fn a_removed_members_user_name_is_in_no_file()
// "bertille-longname" is in the data folder before, and in no file of it after, the server still open
fn two_managers_cannot_demote_each_other()             // from two threads, 50 times: one stays
fn expired_invitations_are_not_listed()                // `now` one second before, at, and after
fn expired_invitations_are_deleted_at_the_start()
fn every_function_ignores_another_household()          // the other's data is unchanged after each
```

- [ ] **Step 2: See them fail.**
- [ ] **Step 3: Implement.** After a removal, `PRAGMA wal_checkpoint(TRUNCATE)` takes the old pages out of `-wal`. A backup that runs at that moment can prevent it: the removal still succeeds, and the next start does it.
- [ ] **Step 4: See everything pass**, with `cargo xtask check`.
- [ ] **Step 5: Commit** `feat(server): store households, members and invitations`

### Task 3: Every request stays in its household (OpenSpec 1.3)

**Files:**
- Create: `crates/server/src/api.rs`
- Modify: `crates/server/src/{main,web}.rs`, `Cargo.toml`, `crates/server/Cargo.toml`

**Interfaces:**
- Consumes: the functions of Task 2
- Produces:
  - `type Identify = fn(&Storage, &HeaderMap) -> Option<Caller>`. The program uses `nobody`, which always gives `None`; group 3 replaces it with sessions. Tests give one that reads a header.
  - `web::router` as it is now, and `web::router_with(storage, page, source, identify)`
  - `ADDRESSES`, one entry for each method and path that needs a member

| Address | Answer |
|---|---|
| `GET /api/members` | `{"members":[{"id":"…","role":"manager","login":true}]}` |
| `PUT /api/members/{member}/role` with `{"role":"manager"}` or `{"role":"member"}` | 204 |
| `DELETE /api/members/{member}` | 204 |
| `GET /api/invitations` | `{"invitations":[{"id":"…","member":null,"expires_at":1798761600}]}` |
| `DELETE /api/invitations/{invitation}` | 204 |

| Refusal | Status | `error` |
|---|---|---|
| No caller | 401 | `not_signed_in` |
| `NotAManager` | 403 | `not_a_manager` |
| Unknown, of another household, or badly written identifier | 404 | `not_found` |
| `LastManager`, `NoLogin`, `HasLogin` | 409 | `last_manager`, `no_login`, `has_login` |
| Body that cannot be read, or over 64 KiB | 400, 413 | `bad_request`, `too_large` |
| The database fails | 503 | `unavailable` |

All of these answers have `cache-control: no-store`. The caller is identified before the path and the body are read.

- [ ] **Step 1: Write the failing tests**

```rust
async fn no_address_reveals_another_household()
// for each of ADDRESSES, as a manager and as a member of household A: with the identifiers of B,
// then with identifiers that nobody has. Status, headers and body are the same, and B is unchanged.
async fn no_address_answers_without_a_caller()         // each of ADDRESSES: 401, same body
async fn the_running_program_accepts_no_caller()       // `web::router`, with the tests' header: 401
async fn a_demoted_manager_is_refused_at_once()        // the same header before and after
async fn every_refusal_has_its_answer()                // the table above
async fn a_member_can_be_made_manager_and_invite()     // role, then GET /api/invitations: 200
fn every_placeholder_is_known_to_the_isolation_test()  // a new `{name}` in ADDRESSES fails here
```

- [ ] **Step 2: See them fail.**
- [ ] **Step 3: Implement.** The router takes its member routes from `ADDRESSES` alone, and a handler there cannot be written without a `Caller`. The database is asked off the threads that answer requests, as `/api/health` does.
- [ ] **Step 4: Break it on purpose:** leave the household out of one query, and see `no_address_reveals_another_household` fail. Undo.
- [ ] **Step 5: See everything pass**, with `cargo xtask check`.
- [ ] **Step 6: Commit** `feat(server): limit requests to the caller's household`

### Task 4: Absence, removal and time zone (OpenSpec 1.4)

**Files:**
- Create: `crates/core/src/household.rs`
- Modify: `crates/core/src/{lib,permission}.rs`

**Interfaces:**
- Consumes: `Id`, `Role`, `Action`, `Refusal`, `may`
- Produces:
  - `struct Profile { name: String }`; its colour comes with group 4
  - `struct Member { id: Id, role: Role, login: bool, away: bool, present: bool, profile: Option<Profile> }`; without a profile, people see "Former member"
  - `struct Household { time_zone: String, members: Vec<Member> }`
  - `enum Change { TimeZone(String), Away { of: Id, away: bool }, Role { of: Id, to: Role }, Remove { of: Id, anonymise: bool } }`
  - `Household::change(&mut self, by: Id, change: Change) -> Result<(), Refusal>`, which changes nothing when it refuses
  - `Refusal::BadTimeZone`: empty, over 64 characters, or with anything but ASCII letters, digits, `/`, `_`, `+` and `-`

- [ ] **Step 1: Write the failing tests**, one for each scenario:

```rust
fn a_member_marks_themself_away_and_back()
fn a_manager_marks_anyone_away()
fn a_member_cannot_mark_another_away()                 // NotAManager, household unchanged
fn a_removed_member_stays_under_their_name()           // present false, login false, name kept
fn an_anonymised_member_leaves_no_name()               // the name is nowhere in the whole household
fn the_last_manager_cannot_be_removed_or_demoted()     // LastManager, household unchanged
fn a_second_manager_can_act_at_once()
fn a_removed_member_can_do_nothing_and_cannot_be_changed()
fn only_a_manager_changes_the_time_zone()              // "America/Montreal"
fn a_time_zone_that_cannot_be_one_is_refused()
```

- [ ] **Step 2: See them fail.**
- [ ] **Step 3: Implement.** Every change asks `may` first.
- [ ] **Step 4: See everything pass**, with `cargo xtask check`.
- [ ] **Step 5: Commit** `feat(core): add absence, removal and time zone`

### Task 5: The household's day in the page (OpenSpec 1.4)

**Files:**
- Create: `web/src/day.test.ts`
- Modify: `web/src/{day,format,formats}.ts` and their tests, `web/src/shell/Today.tsx`, `web/src/screens/Formats.tsx`, `web/scripts/check-texts.ts`, `CONTRIBUTING.md` if it shows a date in a text

**Interfaces:**
- Produces:
  - `type Day = { year: number; month: number; day: number }`, with months from 1 to 12
  - `dayAt(moment: Date, zone?: string): Day`, in the device's zone without one, or with one that the device does not know
  - `useDay(zone?: string): Day`, the same object until the day changes
  - `Formats.date(day: Day, form): Formatted`. It no longer takes a moment, so a day cannot shift with a zone any more. `Formats.time` is unchanged.
  - `formatText`, whose values may be a `Day`

Nothing passes a zone yet, since no household can exist. The header looks as before.

- [ ] **Step 1: Write the failing tests** (`node --test`)

```ts
test("the household's day is the same for a member abroad", …)
// 2027-01-01T00:30 in Paris: { 2027, 1, 1 } for "Europe/Paris", { 2026, 12, 31 } for "America/Montreal"
test("a day is written the same wherever the device is", …)
// { 2026, 12, 28 } in English with France, with TZ set to Pacific/Honolulu, America/New_York,
// Europe/Paris, Asia/Tokyo and Pacific/Kiritimati: "Monday 28 December" and "28/12/2026"
test("days on which the clocks change", …)               // Paris 2026-03-29 and 2026-10-25, first and last minute
test("a zone that the device does not know gives the device's day", …)   // "Mars/Olympus"
test("a day in a text", …)                               // `{day, date, ::EEEEdMMMM}`
```

In `web/e2e/today.spec.ts`, the tests of midnight, sleep and travel stay as they are, and pass.

- [ ] **Step 2: See them fail.**
- [ ] **Step 3: Implement.** `formats.ts` stays the only place that calls `Intl` for what people read; `dayAt` uses it to find numbers, not text. With a zone, midnight is found by looking once a minute, as the page already does while it is in front.
- [ ] **Step 4: See everything pass**, with `cargo xtask build`, `cargo xtask check` and the browser tests.
- [ ] **Step 5: Commit** `refactor(web): keep a day as year, month and day`

### Finish

- [ ] Tick group 1 in `openspec/changes/add-households/tasks.md`, and validate OpenSpec.
- [ ] Review the whole branch, fix, and update the pull request.
