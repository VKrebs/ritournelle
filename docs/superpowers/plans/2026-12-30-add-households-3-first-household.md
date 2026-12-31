# First household and password sign-in — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Someone opens a new server, enters the setup code, creates the household with a user name and a password, writes down a recovery code, and is in. On any other device they sign in with the password, and see their household. They can sign out.

**Architecture:** All secrets live in a *web worker*, a part of the page that runs beside the screen. It loads the encryption (`crates/core`), talks to the server and keeps the member's keys on the device; the screen only gets names and settings. The server checks a value derived from the password, never the password, and hands out a session in a cookie.

**Tech Stack:** As before. New in `server`: `unicode-normalization` 0.1. What the server needs of cryptography comes from `core::crypto`. No new package in `web`.

**Spec:** `openspec/changes/add-households/`: `design.md`, `specs/authentication`, `specs/household-encryption`, `specs/privacy`, and group 3 of `tasks.md`.

## Decisions to review

| Decision | Why | Instead of |
|---|---|---|
| **Sign-in is cut into three pull requests, each with its screens:** this one; then invitations and new devices; then passkeys, the home login system and reset links | After each one you can try something real. As planned before, nothing would have been usable until the last group | All of sign-in without a screen, and all screens at the end |
| **The household has a name,** and its first manager gives it | It was in the prototype, and an invitation needs it: "Join Rue des Lilas". It is sealed like everything else | No name |
| **The recovery code comes before the household is created.** The person types its last 4 characters to confirm | If the page is closed halfway, nothing is left half done | Afterwards, with a reminder |
| **A user name may use any alphabet,** in small letters, without spaces. `Léa` and `léa` are the same | Ritournelle is for every language | Only a to z |
| **Password: 16 characters or more,** typed twice, and not one of 2,000 common ones, a repeated piece, a row of keys, or mostly the user name. The page suggests four or five unrelated words | As decided. The list is loaded only when a password is chosen | Rules about digits and signs, which make passwords worse |
| **After 10 failures in 10 minutes for a user name, one attempt every 30 seconds.** Network addresses are not used | Behind a proxy, all visitors have the same address, or one that a header claims. Someone could keep you from signing in on a *new* device this way; devices that are signed in are not affected | Also counting by network address |
| **A session ends after 90 days without use.** The server notes the day of the last use, not the time | Nobody types a long password every week, and a forgotten device ends by itself | 30 days, or never |
| **The member's keys are kept on the device as they are,** in the browser's storage | They are needed without a connection later on. Hiding them behind a second key in the same storage would only look safer. The page about security says it: who uses your unlocked device reads your household | A key held by the server, which would end use without a connection |
| **Signing in needs HTTPS,** or the machine itself (`localhost`) | The cookie would otherwise cross the network in the clear | A warning only |
| **Restoring a backup signs everyone out** | A session that was ended after the backup would come back to life | Keeping sessions |

Not in this pull request, on purpose: using the recovery code, the list of devices, changing the password, colours, and changing the household's settings. Each has its place in `tasks.md`.

## Global Constraints

- The password, the recovery code, the keys and what opens them never leave the worker, except the recovery code to be shown once. Nothing of them is logged, put in an address, or kept other than as said above.
- `core` has no input or output, no clock and no randomness of its own. `wasm.rs` holds thin wrappers only. All messages are in `wire.rs`, with the format number.
- The first screen never waits for the encryption. The shared program stays under 150,000 bytes compressed.
- Sign-in answers the same for a user name that exists and one that does not: status, body, headers, and the same work done.
- Every request that changes something is refused unless it comes from the app's own page.
- A failing database is answered with 503, never as "not signed in": a device would otherwise forget its keys.
- Texts in `en.json` and `fr.json`; styles in modules with variables; both displays; phones and computers; usable by keyboard and screen reader.
- Never edit a data upgrade that is on `main`: add the next one.
- The tests stay fast: the household of the browser tests is founded once for a run.

## Review Focus

- A wrong clock, a sleeping laptop or two tabs: signing out in one tab must sign out the others, and never sign out by mistake because the server was unreachable.
- Typing: a password with accents from a phone and from a computer, a leading or trailing space pasted along (kept, and said), a user name with a capital that the phone added.
- A slow phone: the screen answers while the password is worked on, a second tap on "Sign in" does nothing.
- Setup sent twice, or by two people at once: one household, and the first person is in even if the answer was lost.
- An answer that shows someone else's household or an old one: nothing is shown, and the reason is said in plain words.

---

### Task 1: What device and server say to each other (OpenSpec 3.1)

**Files:** Create `crates/core/src/device.rs`, `crates/core/src/device/tests.rs`. Modify `wire.rs`, `record.rs`, `household.rs`, `unlock.rs`, and the stored samples of the record.

**Interfaces — Produces:**
- `record::Settings { name: String, time_zone: String, first_day: u8 }`, public, with 1 for Monday to 7 for Sunday. `Change::Settings(Settings)` replaces the time zone alone. The name follows the rules of `names.rs`.
- `unlock::UserName`: `UserName::parse(&str) -> Result<UserName, NotAUserName>`: 1 to 64 characters with at least one letter or digit, without white space, without what `names.rs` calls misleading, and without the signs of ASCII other than `.`, `_` and `-`. It takes a name that is already in its settled form (NFKC, small letters); making and checking that form is left to the page and to the server. `from_password` takes a `&UserName`.
- In `wire.rs`, each a `Message`: `AskWork { user_name }`, `Work` (as an answer), `SignIn { user_name, proof, device }`, `SignedIn { lock }`, `SetUp { code, user_name, work, proof, password_lock, recovery_lock, founding, settings, profile, device }`. `SetUp::check(&self, now) -> Result<Roster, Refused>` says whether the household holds together: a founding, one key lock, both records of the right slots at version 1, both locks of the right length.
- `device::Kept { bundle: Bundle, seen: Seen }`, `to_bytes() -> Zeroizing<Vec<u8>>`, `from_bytes`. `Kept::open(self, &Everything) -> Result<(Opened, Kept), (NotOpened, Kept)>` opens with the place and what was seen before, and gives back what to keep now.
- `Unread::Older`: a record with a lower version, or a lower key number, than this device has seen. It is left out and told.
- `device::set_up(name, settings, profile, user_name, password, rng) -> Result<(SetUpDraft, RecoveryCode), …>`.

- [ ] **Step 1: Failing tests:** `a_device_keeps_what_it_has_seen` (kept, written, read, opened again), `a_record_older_than_the_one_seen_is_left_out`, `a_higher_version_under_an_older_key_is_left_out`, `a_list_without_the_last_known_entry_is_refused_and_the_keys_stay`, `user_names_have_one_form` (a table: empty, 65 characters, space, `Léa` refused as not settled, `léa`, `日本`, `a.b-c_d`, only dots), `a_household_set_up_opens_again_with_its_password_and_its_recovery_code`, `a_set_up_that_lacks_something_is_refused` (each part missing or of another household), `a_message_for_sign_in_is_never_printed` (`Debug` of the proof), stored bytes of each new message.
- [ ] **Step 2: See them fail, write the code, see them pass.** The samples of the record are made again: there is no release yet.
- [ ] **Step 3: Add `stored/README.md`** in `crates/core/src`, which says what the `.bin` files are, that tests rebuild them from fixed secrets, how to make a new one, and that none changes after the first release.
- [ ] **Step 4: Commit** `feat(core): add setting up and signing in`

### Task 2: Sessions and passwords on the server (OpenSpec 3.1, 3.2)

**Files:** Create `crates/server/src/{sign_in.rs,sessions.rs}`, `storage/accounts.rs`, each with tests. Modify `storage.rs` (step 4), `api.rs`, `web.rs`, `backup.rs`, `devices.rs`.

**Step 4 of the database:** table `password` (`account_id` key, `work`, `check_value` 32 bytes, `lock`), `recovery` (`account_id` key, `lock`), `session` (`token_hash` key, `account_id`, `device`, `created_on`, `last_used_on`, as days). A column `secret`, 32 random bytes, in `server`.

**Interfaces — Produces:**

| Address | Who | Does |
|---|---|---|
| `GET /api/session` | anyone | `{"state": "new"}`, `"signed_out"` or `"signed_in"` |
| `POST /api/session/work` | anyone | `AskWork` → `Work`. For an unknown name, work whose salt is made from the name with `secret` |
| `POST /api/session` | anyone | `SignIn` → `SignedIn` and the cookie |
| `DELETE /api/session` | a session | ends it, and takes the cookie away |
| `PUT /api/account/password-lock` | a session | replaces the lock of the caller's own password, for the same keys and a newer place |

- The cookie: `__Host-ritournelle`, 32 random bytes, `Secure; HttpOnly; SameSite=Strict; Path=/`, for 90 days, sent again on the first use of a day. Only its SHA-256 is stored.
- `Identify` gives `Result<Option<Caller>, Denied>`. `Caller` carries its session, and each transaction of `households.rs` first asks whether that session is still there. So a session that ends while a body is on its way changes nothing.
- The value that proves the password is stored as SHA-256 with a purpose, and compared in constant time.
- `from_our_page(headers)`: `Sec-Fetch-Site: same-origin`; if a browser does not send it, an `Origin` whose host is that of `Host`. Applied once, before anything else, to every method but GET and HEAD.
- `OPEN_ADDRESSES`, a list like `ADDRESSES`: a test fails if an address of the app is in neither.
- `Storage::set_up(&SetUp, now) -> Result<Token, Denied>` stores the account, the password, both locks, the household with its first entry, key lock and records, and a session, in one transaction that first asks that there is no account. Its address and the code come in Task 3; the tests here use it to have someone who can sign in.
- `Attempts`: in memory, at most 10,000 names, the oldest forgotten; it takes the time as a value. Over the limit: 429 `wait`, with `Retry-After`, for known and unknown names alike, without looking at the proof.

- [ ] **Step 1: Failing tests:** `the_right_password_opens_a_session`, `a_wrong_password_and_an_unknown_name_get_the_same_answer` (whole answers compared, also after 10 failures), `an_unknown_name_gets_the_same_work_each_time`, `after_ten_failures_an_attempt_every_thirty_seconds`, `an_ended_session_is_refused_at_once`, `a_session_that_ends_while_a_request_is_sent_changes_nothing`, `a_failing_database_is_not_a_missing_session`, `a_session_ends_after_90_days_without_use`, `only_the_day_of_use_is_kept`, `a_request_from_another_site_is_refused` (table of headers, all addresses), `every_address_is_for_members_or_open_on_purpose`, `the_cookie_is_hidden_from_scripts_and_bound_to_this_server`, `no_secret_is_in_the_data_folder_or_the_log` (token, proof, password), `restoring_a_backup_ends_every_session`, `a_lock_of_other_keys_is_not_taken` (what the server can see: length, and that it is the caller's own), isolation of the new addresses.
- [ ] **Step 2: See them fail, write the code, see them pass**
- [ ] **Step 3: Commit** `feat(server): add sessions and password sign-in`

### Task 3: First start of a server (OpenSpec 3.3)

**Files:** Create `crates/server/src/first_start.rs`. Modify `web.rs`, `main.rs`, `advice.rs`, `storage/accounts.rs`, `docs/hosting.md`.

**Interfaces — Produces:** `POST /api/setup/code` (204, or 403 `wrong_code`), `POST /api/setup` with `SetUp` → 204 and the cookie.

- While there is no account, each start makes a new code, 16 characters of the alphabet of the recovery code in 4 groups, and writes it to standard error, whatever `RITOURNELLE_LOG` says. Only its fingerprint stays in memory. Small letters, spaces and dashes do not matter when it is typed.
- `Storage::set_up` of Task 2 does the storing. The same `SetUp` sent again, within the time that the code is known, gets a session and changes nothing.
- The guide says where to read the code, for Docker and without it.

- [ ] **Step 1: Failing tests:** `the_code_works_once`, `without_the_code_nothing_is_created`, `the_code_is_said_even_when_the_log_is_off`, `a_server_with_an_account_has_no_code`, `of_two_set_ups_at_once_one_wins`, `a_set_up_sent_again_is_answered_and_not_done_twice`, `a_set_up_that_fails_halfway_leaves_nothing`, `nobody_can_register_uninvited` (every open address, after setup), and in `tests/serve.rs` a real program that is set up, stopped, started again and signed in to.
- [ ] **Step 2: See them fail, write the code, see them pass**
- [ ] **Step 3: Commit** `feat(server): set up the first household with a one-time code`

### Task 4: The keeper: encryption beside the screen (OpenSpec 3.1)

**Files:** Create `web/src/keeper.ts` (for the screens), `web/src/keeper/{worker.ts,store.ts,server.ts,messages.ts}` with tests. Modify `crates/core/src/wasm.rs`, `web/src/core.ts`, `main.tsx`, `xtask/src/size.rs`, `web/e2e/`.

**Interfaces — Produces:**

```ts
type Household = { name: string; timeZone: string; firstDay: number; me: string;
  members: { id: string; name: string | null; manager: boolean }[]; unread: Unread[] };
type Failure = "wrong" | "wait" | "unreachable" | "out_of_step" | "too_new" | "other_household" | "failed";
keeper.state(): Promise<"new" | "signedOut" | "signedIn">;
keeper.checkCode(code: string): Promise<void>;                 // each rejects with a Failure
keeper.prepare(input: SetUpInput): Promise<{ recoveryCode: string }>;
keeper.setUp(): Promise<Household>;
keeper.signIn(userName: string, password: string): Promise<Household>;
keeper.open(): Promise<Household>;
keeper.signOut(): Promise<void>;
```

- The worker loads the shared program, makes the requests and keeps `Kept` in IndexedDB. The page keeps one mark in `device.ts`, "someone is signed in here", so that the first drawing knows which screen to show.
- It brings the password to NFC and the user name to NFKC, small letters, NFKC. It does one thing at a time.
- `not_signed_in` deletes what is kept and tells every tab (`BroadcastChannel`). Nothing else does. An `other_household` or an older list deletes nothing, shows nothing, and says why.
- After a sign-in, if the list has gone on, the password's lock is made again with the new place.
- The version on **About** comes from the page's own build, so that it no longer waits for the shared program.

- There is no screen for it yet. The browser tests of this task load a small page that is built beside the app into `target` and never into it, as the test values of the encryption are.

- [ ] **Step 1: Failing tests,** in the browser, against a server of their own: `the first screen does not wait for the encryption` (the file is held back, and the screen is there), `the screen answers while a password is worked on` (no pause above 100 ms), `the password and the recovery code are in no request` (every body, address and header, also in other encodings), `accents typed in two ways open the same household`, `signing out in one tab signs out the other`, `an unreachable server signs nobody out`, `a list from before the last known change is refused`. In Node: the store, the form of names, the failures.
- [ ] **Step 2: See them fail, write the code, see them pass**
- [ ] **Step 3: Measure** the size of the shared program, and the time to the first screen on a slowed-down processor (Chrome's 6×) before and after. Write both into the plan.

  | Measured on 2026-12-30 | Before | After |
  |---|---|---|
  | The shared program, compressed (150,000 bytes allowed) | 6,482 bytes, the version alone | 134,937 bytes |
  | First screen painted, first visit, Chrome's 6× | 560 ms | 576 ms |
  | First screen painted, kept on the device, Chrome's 6× | 364 ms | 356 ms |

  The times are medians of 40 openings each, taken in turns on a busy machine with two processors. Half of them lie within 45 to 80 ms, so the differences say nothing.

- [ ] **Step 4: Commit** `feat(web): keep keys and encryption in a worker`

### Task 5: Sign-in screen and signing out (OpenSpec 3.4)

**Files:** Create `web/src/session.ts`, `web/src/screens/SignIn.tsx`, `web/src/parts/{Field,PasswordField,Form}.tsx` with their modules. Modify `App.tsx`, `Shell`, `Household.tsx`, `day.ts` users, languages.

- Before sign-in, every address shows this screen, except **About** and **What this server knows**, which it links to. It follows the approved prototype: the name of the product, "Welcome back", two fields, one button, the ribbon below. "New here? You need an invitation from a household." There is no way to register.
- "Forgot your password?" says that nothing opens the household without it in this version, and that reset links and the recovery code will.
- Fields are real form fields with `autocomplete="username"` and `"current-password"`, so that password managers work. The password can be shown. A phone does not capitalise the user name.
- One message for a wrong name or password. Waiting is said with the time left, and the button comes back by itself.
- Over plain HTTP, the screen says why nobody can sign in, and who can change it.
- Signed in, **Household** shows its name, its members, who manages it, and **Sign out**. The date in the header is that of the household's time zone.
- After signing in, the address that was asked for is shown, and the focus is on its heading.
- On a server without a household, a sentence says so until Task 6 puts the first start there.

- [ ] **Step 1: One household for all browser tests:** a setup step founds it once, through the page of Task 4, and saves the state of the browser; tests with a server of their own copy its data folder. Compare the time of all browser tests before and after, and write both down.
- [ ] **Step 2: Failing browser tests** for each line above, on both sizes and displays, with the accessibility check, and with the keyboard alone.
- [ ] **Step 3: See them fail, write the code, see them pass**
- [ ] **Step 4: Commit** `feat(web): add the sign-in screen`

### Task 6: First-start screens (OpenSpec 3.4)

**Files:** Create `web/src/screens/FirstStart.tsx` with its steps, `web/src/passwords.ts`, `web/src/common-passwords.txt`, `web/scripts/common-passwords.ts`, tests.

Four steps, with the place among them said ("Step 2 of 4"), and a way back that keeps what was typed:

1. **Setup code,** with where to find it. It is checked before going on.
2. **The household:** its name, your name, and what was taken from this device: its time zone and the first day of its weeks, both to change here.
3. **How you sign in:** user name, password, and what is wrong with it while typing stops, not at each key.
4. **Recovery code,** in 7 groups of 4, to copy, save as a text file or print. What it is for, and that without it and without the password everything is lost for good. The person types the last 4 characters. Then **Create the household**.

- `passwordProblem(password, userName): TextName | null` with the rules of the decisions. The list is 2,000 common passwords of 16 characters or more from SecLists (MIT), of which about the first 850 are in the order of their use; the check against known leaks (6.5) does more, written by a script, with its licence named beside it. It is a file of its own, loaded in step 3.

- [ ] **Step 1: Failing tests.** In Node, `passwordProblem` with a table. In the browser: a whole first start in English on a phone and in French on a computer, the wrong code, going back, closing the page in step 4 (nothing exists), the answer lost on the way (the second try gets in), the wrong last characters, a password manager's fields, both displays, the keyboard alone, 200% text.
- [ ] **Step 2: See them fail, write the code, see them pass**
- [ ] **Step 3: Commit** `feat(web): add the first start`

### Task 7: Say what is true now (OpenSpec 3.5)

**Files:** `web/src/screens/ServerKnows.tsx`, languages, `docs/security.md`, `docs/hosting.md`, `README.md`, `CONTRIBUTING.md`.

- **What this server knows:** user names, the number of members and who manages, devices with the browser and system and the day of their last use, when something changes and roughly how much; what it cannot read; that it delivers the app itself and a dishonest operator could change it.
- `docs/security.md`: what was "planned" and is now there, with its tests; keys on the device; someone who keeps you from signing in on a new device; the work asked for an unknown name never changes, which over years could tell it from a known one.
- `docs/hosting.md`: the first start, HTTPS needed for signing in, a restored backup signs everyone out, what to do when the setup code is lost.

- [ ] **Step 1: A browser test compares each statement of the page** with a real data folder and log after a first start: the user name is in it, the names are not.
- [ ] **Step 2: Commit** `docs: say what sign-in changes`

### Finish

- [ ] Review the whole branch, and once as an attacker: a stranger at the open addresses, a page of another site, a dishonest server towards the worker, someone with the data folder.
- [ ] Go through a first start and a sign-in in a real browser by hand, on both sizes, and look at the pictures.
- [ ] Tick group 3 in `tasks.md`, validate OpenSpec, wait for all checks on GitHub, update the pull request.
