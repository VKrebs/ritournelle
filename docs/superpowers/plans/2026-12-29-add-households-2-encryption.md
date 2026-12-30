# Encryption Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** What a household writes is sealed on a member's device, and the server keeps it without being able to read it. A forbidden change is refused by the server where it can tell, and ignored by every other device in any case. Nothing changes on the screen, and nobody can sign in before group 3.

**Architecture:** All of the encryption is in `crates/core`, which the browser and the server share. Two things are stored: a *list of members*, made of signed changes that the server can read and check, and *records*, which are sealed and hold parts signed by who wrote them. The server runs the same check of the list as the devices do. The addresses of group 1 that changed roles and members are replaced by one that takes a signed change.

**Tech Stack:** New in `core`: `chacha20poly1305` 0.11, `argon2` 0.6, `ed25519-dalek` 3, `ml-dsa` 0.1, `hpke` 0.15 (X-Wing, which is X25519 with ML-KEM-768; HKDF-SHA-256; ChaCha20-Poly1305), `hkdf` 0.13, `sha2` 0.11, `rand_core` 0.10, `zeroize` 1, `serde` 1, `postcard` 1. For the browser only: `getrandom` 0.4. A trial before the work gave about 70 kB after compression. What was built takes about 119 kB when all of it is used, of the 150 kB allowed for the program shared with the browser; group 3 has to settle where the rest comes from.

**Spec:** `openspec/changes/add-households/`: `design.md` (End-to-end encryption), `specs/household-encryption/spec.md`, and group 2 of `tasks.md`.

## Global Constraints

- No cryptography is written by hand: only the libraries above, combined in `crypto.rs`. Every other module goes through it.
- `core` has no input or output, no clock, and no randomness of its own: functions that need randomness take `&mut impl CryptoRng`.
- A secret is wiped from memory when dropped, cannot be printed (`Debug` shows only its type), and is never compared with `==`.
- Every use of a key has its own purpose, a text such as `ritournelle/v1/record`. It goes into the derived key, the sealed data and what is signed, so that nothing made for one use works for another.
- Whatever a quantum computer could break is doubled: keys are locked with X25519 and ML-KEM-768 together, and signatures are made with Ed25519 and ML-DSA-65 together. An attacker has to break both, and both signatures must fit. What is only sealed, derived or stretched uses 256-bit keys, which such a computer does not break. The recovery code has 128 bits, so that people can write it down; that is out of reach too.
- A signature is checked on the exact bytes received, before they are read. Bytes left over after reading are an error.
- Every stored form begins with a format number, 1. A test holds stored bytes of each form, so that a change of format cannot go unnoticed.
- What fails to open says only that it does not open, never why, and nothing panics on data from outside.
- The server never receives a household key, a member's secret, a link's secret, a recovery code or a password.
- Steps in `STEPS` that exist are never edited.
- Tests fail first and are fast. Password tests use the smallest work, except one.
- Commits and pull request titles follow Conventional Commits, one line only: no body, no footer, no co-author line.

## Review Focus

1. A dishonest server answers a sign-in with very little password work, to make the password easy to guess from what it receives: the device refuses. (Task 3)
2. Two managers change the members at the same moment: the second is told to look again, and nothing is half stored. (Task 7)
3. A removal happens while an invitation is open: the link still works, and gives the new key. (Tasks 5 and 7)
4. A removed member is still on an old device with a copy of everything: old content opens, nothing new does. (Tasks 2 and 7)
5. The server gives back an older list, or a list without its last changes: a device that has seen more refuses it. One that has seen nothing cannot know; `add-offline-sync` closes this. (Task 5)

## Decisions to review

| Decision | Why | Instead of |
|---|---|---|
| The server can read the list of members: numbers, roles, public keys, invitations. It keeps every change since the founding | It may know these already, and so it can check signatures and rights itself. Devices need the whole list to trust it. It holds no name, no user name and no time | Sealing it: the server could then only believe what it is told |
| Being away is in the same sealed record as the name, language and formats | The server sees that something about Sam changed, not that Sam left. If a manager marks Sam, who has a login, the server can infer it, as a manager may change nothing else there | A record of its own, which would show when a home may be empty |
| Each part of a record is signed by who wrote it | A manager can mark Sam as away, but not change Sam's name, and any device can tell | One signature for all |
| Records are filled up to steps of 8 KiB | Each signed part takes about 3.4 kB, so a smaller step would show whether someone was ever marked as away | Exact sizes |
| Keys are locked to a member with `hpke`, a published standard. The crate had one review by Cloudflare, of an older version, and no paid audit | The alternative is to combine the parts ourselves | Combining the parts by hand |
| Resistant to quantum computers from the start, with today's method and a new one together. The libraries for the new ones (ML-KEM, ML-DSA) were never audited | Content copied today could be opened years later. If a new library is weak, today's method still holds | The new methods alone, or adding them later, when everything would have to be locked again |
| A public key is about 3 kB and a signature about 3.4 kB | The price of the new methods. A household has few of them | Smaller keys that are not resistant |
| A password costs 64 MB of memory and 3 passes: about a quarter of a second here, perhaps a second on a phone | Makes guessing slow. It can be raised later, as each lock says its own work | Less, for older phones |
| The recovery code has 28 letters and digits in 7 groups of 4, without I, L, O and U | Cannot be guessed, can be read aloud, and a typing mistake is noticed at once | 24 words, which would need a list for each language |
| Approving a device compares 6 digits | The other side is bound before the digits exist, so a dishonest server has one chance in a million for each time that a device takes part. The devices therefore take part only when the person taps, once for each tap | Longer codes, which people do not compare |
| A new household key can be made by someone who never got the one before. The server keeps all locks and older keys | A member with a modified app could otherwise announce a false key and make everything older unreadable for good | Demanding a complete chain of keys |
| A record whose parts cannot all be read is not written over, unless the person asks for it | A missing key or an old list would otherwise lose a name without a word | Replacing it |
| Every removal brings a new household key, also of someone who never had one | One rule | An exception to get wrong |
| `/api/members` and `/api/invitations` of group 1 disappear | Nothing uses them yet, and one address for all signed changes is one place to check | Keeping two ways to change a role |

**After the attacker review** (details in the commits):

| Decision | Why | Instead of |
|---|---|---|
| Each new household key comes with as many older ones, sealed with it, as give back everything that its author can read | One false link in a chain made everything older unreadable, on an honest server | Sealing only the one before, or all of them each time, which grows without end |
| Cancelling an invitation, joining, and losing the manager's role also bring a new household key | Someone with an old link and an old copy of the server's data could otherwise read what is written later | A new key only after a removal |
| A manager who loses the role loses the invitations that they created. **This changes a decision of group 1** | They could come back with one as a new member, and stay after being removed | Leaving them valid |
| The end of an invitation is in the signed list | Devices would otherwise lock new keys to expired links | Only the server knowing it |
| Each signed part and each locked member key names the last entry of the list that its author knew | Two devices that a server keeps on two lists notice it, and a new device cannot be shown an older list than the one that approved it | Naming only a number |
| The server limits changes that make the list longer: new keys (5 a day and 30 a year for each member), and adding, inviting or making someone a manager (100 a day and 1000 a year for a household). Removing, cancelling and taking a role away are never limited | The list is never shortened, and a long one slows the server for everyone | No limit |
| The server deletes expired links every hour, not only when something else changes | Backups would otherwise go on holding a lock for them | At the next change or start |

## Files

| File in `crates/core/src` | Responsibility |
|---|---|
| `crypto.rs` | Sealing, locking to a public key, signing, deriving; the only one that uses the libraries |
| `keys.rs` | A member's keys, a link's keys, the household's keys |
| `unlock.rs` | Password, passkey and recovery code, and what they lock |
| `approval.rs` | Handing a member's keys to a new device |
| `roster.rs` | The list of members and its rules |
| `record.rs` | Sealed records and their signed parts |
| `household.rs` | The household as a device shows it, put together from the list and the records |
| `wire.rs` | What devices and the server send each other |
| `vectors.rs` | Published test values; compiled for tests and for the browser test only |

On the server: `storage/households.rs`, `api.rs`, and a third step in `STEPS`.

---

**The tasks below stand as they were first written.** Where a later decision above, or the code, says something else, these win: among others, the end of an invitation is signed, more changes bring a new household key, several older keys can come with a change or alone (`/api/household/older-keys`), and `making.rs` makes whole changes.

### Task 1: Building blocks (OpenSpec 2.1)

**Files:**
- Create: `crates/core/src/{crypto,vectors}.rs`, `web/e2e/vectors.spec.ts`
- Modify: `crates/core/{Cargo.toml,src/lib.rs,src/wasm.rs}`, `Cargo.toml`, `xtask/src/main.rs`

**Interfaces:**
- Produces:
  - `struct Secret([u8; 32])`: `random(rng)`, `from_bytes`, `derive(&self, purpose: &str) -> Secret`
  - `seal(key: &Secret, purpose: &str, about: &[u8], content: &[u8], rng) -> Vec<u8>`: format number, 24 random bytes, XChaCha20-Poly1305 with the key derived for `purpose`, bound to `about`
  - `open(key, purpose, about, sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>, Unreadable>`
  - `lock_to(to: &ReceivingPublic, purpose, about, content, rng) -> Result<Vec<u8>, UnusableKey>` and `unlock(with: &Receiving, purpose, about, locked) -> Result<Zeroizing<Vec<u8>>, Unreadable>`: HPKE with X-Wing. It does not say who locked it: the caller checks that another way
  - `struct Receiving` and `struct Signing`, each made from a `Secret`, with `public()`: `ReceivingPublic` (1216 bytes) and `SigningPublic` (Ed25519, then ML-DSA-65: 1984 bytes)
  - `Signing::sign(&self, purpose, content) -> Signature` (3373 bytes, in the same order), `verify(public: &SigningPublic, purpose, content, signature: &Signature) -> Result<(), Unreadable>`: both must fit, Ed25519 strictly
  - `stretch(password: &[u8], salt: &[u8; 16], memory_kib: u32, passes: u32) -> Secret`: Argon2id, one lane
  - `fingerprint(purpose, content) -> [u8; 32]`: SHA-256
  - `vectors::check() -> Vec<(&'static str, bool)>`

- [x] **Step 1: Write the failing tests.** `vectors.rs` checks the libraries with the settings used here against XChaCha20-Poly1305 (draft-irtf-cfrg-xchacha, A.3.1), Argon2id (RFC 9106, 5.3), HKDF-SHA-256 (RFC 5869, A.1), Ed25519 (RFC 8032, 7.1, tests 1 to 3), ML-DSA-65 (Wycheproof), and HPKE with X-Wing, HKDF-SHA-256 and ChaCha20-Poly1305 (test vectors of draft-ietf-hpke-pq, opening the first message). Then, in `crypto.rs`:

```rust
fn what_is_sealed_opens_only_with_the_same_key_purpose_and_about()
fn a_change_of_any_byte_is_noticed()                 // sealed, locked and signed: each byte in turn
fn sealing_twice_gives_different_bytes()
fn both_signatures_must_fit()                        // each half replaced by one of another key
fn both_halves_of_a_lock_count()                     // each half of the public key replaced
fn anything_too_short_is_unreadable()                // every length from 0 to the shortest real one
fn a_signature_for_one_purpose_does_not_serve_another()
fn secrets_cannot_be_printed()                       // Debug output holds no byte of them
fn stored_forms_still_open()                         // fixed bytes of format 1
```

- [x] **Step 2: See them fail.**
- [x] **Step 3: Implement.**
- [x] **Step 4: Check the same values in the browser.** The feature `vectors` exports `check_vectors()`. `cargo xtask check` builds that variant into a folder of its own, never into the app, and one Playwright test runs it in Chromium, with real randomness from `getrandom` for one round of sealing and locking. It prints the compressed size of the variant and refuses it over the budget of the app.
- [x] **Step 5: See everything pass**, with `cargo xtask check`.
- [x] **Step 6: Commit** `feat(core): add the building blocks for encryption`

### Task 2: Keys (OpenSpec 2.2)

**Files:** Create `crates/core/src/keys.rs`

**Interfaces:**
- Consumes: `crypto`
- Produces:
  - `struct Public { sign: SigningPublic, receive: ReceivingPublic }`
  - `MemberSecret` and `LinkSecret`, 32 bytes each, both with `random(rng)`, `public()`, and signing and receiving keys derived for their own purposes
  - `struct HouseholdKey { number: u32, … }`: `first(rng)`, `after(&self, household: Id, announced: &KeyNotice, rng) -> Option<(HouseholdKey, Older)>`, where `Older` is the newest key that the caller holds, sealed with the new one; `fingerprint()`; `lock_for(&self, household: Id, holder: Id, to: &Public, rng) -> Vec<u8>`; `unlock(household, holder, with, locked, expected: &KeyNotice) -> Result<HouseholdKey, Unreadable>`
  - `struct KeyNotice { number: u32, fingerprint: [u8; 32] }`, which the list of members signs
  - `KeyRing::open(household: Id, newest: HouseholdKey, older: &[Older], notices: &[KeyNotice]) -> Result<KeyRing, Unreadable>`, `get(number: u32) -> Option<&HouseholdKey>`, `newest()`

- [x] **Step 1: Write the failing tests**

```rust
fn a_member_with_the_newest_key_reads_everything()    // four keys, content of each
fn a_removed_member_reads_old_content_and_nothing_new()
// with the ring up to key 2 and every byte that the server holds after key 3
fn a_key_for_one_member_or_household_does_not_open_for_another()
fn a_key_that_the_list_does_not_announce_is_refused() // a server that makes its own household key
fn a_missing_or_swapped_older_key_is_unreadable()
fn a_link_and_a_member_never_share_keys()             // same bytes, different keys
```

- [x] **Steps 2 to 4:** see them fail, implement, see `cargo xtask check` pass.
- [x] **Step 5: Commit** `feat(core): add member and household keys`

### Task 3: Unlocking (OpenSpec 2.3)

**Files:** Create `crates/core/src/unlock.rs`

**Interfaces:**
- Produces:
  - `struct Bundle { household: Id, member: Id, secret: MemberSecret, anchor: Anchor }`, with `Anchor([u8; 32])`, the fingerprint of the first change in the list of members
  - `struct Work { memory_kib: u32, passes: u32, salt: [u8; 16] }`; `Work::new(rng)` asks for 65536 and 3
  - `from_password(user_name: &str, password: &str, work: &Work) -> Result<(Proof, UnlockKey), WeakWork>`. `Proof` goes to the server, `UnlockKey` never leaves the device, and neither can be found from the other. Refused under 65536 and 3, and over 4 times either. In tests only, the lower limit can be passed.
  - `from_passkey(prf: &[u8; 32]) -> UnlockKey`
  - `RecoveryCode::random(rng)`, `Display` as `XXXX-XXXX-XXXX-XXXX-XXXX-XXXX-XXXX`, `FromStr`, `unlock_key()`: 128 random bits in 26 characters of Crockford's base 32, and 2 check characters that notice any one or two wrong ones. Reading ignores case, spaces and dashes, and takes O for 0, I and L for 1.
  - `enum Means { Password, Passkey, Recovery }`; `lock(bundle, means, key: &UnlockKey, rng) -> Vec<u8>`, `unlock(…) -> Result<Bundle, Unreadable>`

- [x] **Step 1: Write the failing tests**

```rust
fn each_means_opens_the_same_bundle()
fn one_means_does_not_open_the_lock_of_another()
fn the_proof_does_not_unlock()
fn a_wrong_password_does_not_unlock()
fn work_that_a_server_made_too_easy_is_refused()      // 65535 and 3, 65536 and 2, 0 and 0
fn work_that_would_freeze_the_device_is_refused()
fn a_recovery_code_reads_back_however_it_is_typed()
fn one_wrong_character_in_a_recovery_code_is_noticed() // each place, each other character
fn two_swapped_neighbours_are_noticed()
fn the_real_work_gives_the_expected_values()          // the one slow test, fixed values
```

- [x] **Steps 2 to 4:** see them fail, implement, see `cargo xtask check` pass.
- [x] **Step 5: Commit** `feat(core): add unlocking by password, passkey and recovery code`

### Task 4: Approving a device (OpenSpec 2.4)

**Files:** Create `crates/core/src/approval.rs`

The four messages go through the server. The new device is bound to its key before it learns the other's, so a server in the middle cannot search for keys whose digits agree.

The person confirms on both devices. Confirming only on the known one would leave the new one open to a server that plays the known device and sends keys of its own.

| # | From | Content |
|---|---|---|
| 1 | New device | Fingerprint of its public key and 32 random bytes |
| 2 | Known device | A signing key made for this approval, its public half, and 32 random bytes |
| 3 | New device | Its public key and the random bytes |
| 4 | Known device, once the member has confirmed the digits | The bundle, locked to the new device's key and signed, with everything exchanged, by the key of message 2 |

**Interfaces:**
- Produces: states as types, each step using up the one before. New device: `NewDevice::start(member: Id, rng) -> (NewDevice, Vec<u8>)`, `NewDevice::reveal(self, second: &[u8]) -> Result<(Revealed, Vec<u8>), Unreadable>`, `Revealed::code() -> Code`, `Revealed::confirm(self) -> Confirmed`, `Confirmed::finish(self, fourth: &[u8]) -> Result<Bundle, Unreadable>`. Known device: `KnownDevice::answer(member: Id, first: &[u8], rng) -> Result<(KnownDevice, Vec<u8>), Unreadable>`, `KnownDevice::check(self, third: &[u8]) -> Result<Checked, Unreadable>`, `Checked::code() -> Code`, `Checked::approve(self, bundle: &Bundle, rng) -> Result<Vec<u8>, Unreadable>`. `confirm` and `approve` stand for the person saying, on that device, that the digits match. `Code` shows 6 digits as `123 456`, made from the member and everything exchanged.

- [x] **Step 1: Write the failing tests**

```rust
fn both_devices_show_the_same_code_and_the_bundle_arrives()
fn a_swapped_public_key_gives_different_codes()       // in message 2, and with a whole false new device
fn a_new_device_cannot_change_its_key_after_message_one()
fn a_bundle_from_someone_else_is_refused()            // locked to the right key, by another sender
fn nothing_can_be_done_twice_or_out_of_order()
fn a_code_keeps_its_zeros_in_front()
```

The codes in these tests come from fixed randomness, so that two that must differ never agree by chance.

- [x] **Steps 2 to 4:** see them fail, implement, see `cargo xtask check` pass.
- [x] **Step 5: Commit** `feat(core): add approval of a new device`

### Task 5: The signed list of members (OpenSpec 2.5)

**Files:**
- Create: `crates/core/src/roster.rs`
- Modify: `crates/core/src/{permission,household}.rs`; roles and removal move from `Household::change` to the list, with their tests

**Interfaces:**
- Produces:
  - `struct Entry { household: Id, number: u32, previous: [u8; 32], by: Id, change: RosterChange, key: Option<KeyNotice> }`
  - `enum RosterChange { Found { member: Id, public: Public }, Add { member: Id }, Invite { invitation: Id, to: Option<Id>, public: Public }, CancelInvitation { invitation: Id }, Join { invitation: Id, member: Id, public: Public }, ChangeRole { of: Id, to: Role }, Remove { of: Id }, RenewKeys { public: Public } }`
  - `struct SignedEntry { entry: Vec<u8>, signature: Signature, second: Option<Signature> }`; `second` is made with the key of the link for `Join`, and with the new key for `RenewKeys`; nothing else has one
  - `Roster::found(household, member, secret: &MemberSecret, key: &HouseholdKey) -> (Roster, SignedEntry)`
  - `Roster::read(entries: &[SignedEntry], anchor: &Anchor) -> Result<Roster, Refused>`, for devices
  - `Roster::accept(&mut self, &SignedEntry) -> Result<(), Refused>`; `Roster::write(&self, by, change, key, secret) -> Result<SignedEntry, Refused>`, and `join(…)`, which signs twice
  - `Roster::{people() -> Vec<Person>, former(), public_of(Id), invitations(), key() -> &KeyNotice, notices() -> &[KeyNotice], anchor(), number(), at(number) -> Option<View>}`; `View` gives the people and public keys at an earlier number
  - `Roster::continues(&self, known: &Roster) -> bool`: whether it holds everything of the one that the device already knows
  - `enum Refused { NotAllowed(Refusal), OutOfDate, Broken }`
  - `Action::RenewKeys`, open to every member with a login, for a lost device

Rules, besides `may`: `Found` comes first and only then. The number and fingerprint follow the previous entry (`OutOfDate` if not). An identifier is new, and not all zeros. `Join` answers an open invitation, for the member it names, and uses it up. `Remove` and `RenewKeys` announce the next household key, and nothing else does. A removal drops the invitations created by the member and those for them. `RenewKeys` drops those that its author created, as a lost device may hold their links.

- [x] **Step 1: Write the failing tests**

```rust
fn a_household_from_its_founding_to_a_removal()       // every kind of change, read again from bytes
fn every_forbidden_change_is_refused()                // the table of permissions, signed correctly
fn a_change_signed_by_someone_else_is_refused()
fn a_list_with_an_entry_changed_removed_or_swapped_is_refused()   // each entry in turn
fn another_household_is_refused_by_the_anchor()       // a false list with the same invitation in it
fn nobody_joins_without_the_link()
fn a_link_works_once()
fn the_link_of_a_removed_manager_stops_working()
fn the_links_of_a_lost_device_stop_working()
fn nobody_renews_to_a_key_that_is_not_theirs()
fn two_changes_made_at_once_cannot_both_be_accepted() // the second: OutOfDate
fn a_removal_without_a_new_key_is_refused()
fn a_device_refuses_a_list_shorter_than_the_one_it_knows()
fn stored_forms_still_open()
```

- [x] **Steps 2 to 4:** see them fail, implement, see `cargo xtask check` pass.
- [x] **Step 5: Commit** `feat(core): add the signed list of members`

### Task 6: Sealed records (OpenSpec 2.5)

**Files:** Create `crates/core/src/record.rs`; modify `crates/core/src/household.rs`

**Interfaces:**
- Produces:
  - `enum Slot { Household, Member(Id) }`; `struct SealedRecord { slot: Slot, version: u32, key: u32, sealed: Vec<u8> }`, at most 32 KiB, bound to the household, slot, version and key number
  - `struct Part { by: Id, roster: u32, content: Vec<u8>, signature: Signature }`, signed with the household, the slot, the kind of part and the version of the record that it was written for; `roster` is the number of the list when it was written
  - Household record: `Settings { time_zone: String }`. Member record: `Profile { name: String }` and `Away(bool)`. A name has 1 to 50 characters, without spaces around it.
  - `Household::open(roster: &Roster, keys: &KeyRing, records: &[SealedRecord]) -> Household`, which leaves out what is not allowed and lists it in `ignored: Vec<Slot>`; `Household::write(&self, by, secret, change: Change, …) -> Result<SealedRecord, Rejected>`, which keeps the other parts as they are

- [x] **Step 1: Write the failing tests**

```rust
fn a_household_reads_back_as_written()
fn settings_written_by_a_member_are_ignored()         // sealed and signed correctly, not a manager
fn a_name_written_by_someone_else_is_ignored()        // by a manager, for a member with a login
fn a_manager_names_a_member_without_a_login()
fn a_manager_marks_a_member_away_and_the_name_stays_theirs()
fn a_part_moved_to_another_member_is_ignored()
fn a_record_given_for_another_slot_version_or_household_is_unreadable()
fn records_of_the_same_step_have_the_same_size()      // away or back, "Al" or "Maximilienne"
fn one_bad_record_does_not_hide_the_others()
fn a_member_without_a_record_has_no_name()
fn stored_forms_still_open()
```

- [x] **Steps 2 to 4:** see them fail, implement, see `cargo xtask check` pass.
- [x] **Step 5: Commit** `feat(core): add sealed records`

### Task 7: The server keeps what it cannot read (OpenSpec 2.5)

**Files:**
- Create: `crates/core/src/wire.rs`
- Modify: `crates/server/src/{api,storage}.rs`, `crates/server/src/storage/households.rs`, `CONTRIBUTING.md` (what the server checks and what devices check)

**Interfaces:**
- Consumes: all of the above
- Produces: `wire::Everything { entries, locks: Vec<(u32, Vec<u8>)>, older: Vec<Older>, records, invitations: Vec<(Id, i64)> }` and `wire::Submitted { entry: SignedEntry, older: Option<Older>, locks: Vec<(Id, Vec<u8>)>, record: Option<SealedRecord>, forget: bool }`, sent as `application/octet-stream`, at most 256 KiB. Refusals stay JSON.

| Address | Does |
|---|---|
| `GET /api/household` | `Everything` that the caller's device needs, read in one transaction; `locks` are the caller's own, for every household key; times of expiry only for managers |
| `POST /api/household/changes` | Takes `Submitted`, checks the entry with `Roster::accept`, and stores all of it in one transaction |
| `PUT /api/household/record` | Takes the household's record, from a manager |
| `PUT /api/members/{member}/record` | Takes a member's record, from that member or a manager |

| Change | Comes with |
|---|---|
| `Add` | the member's record, version 1 |
| `Invite` | the present key, locked for the invitation; the server sets the expiry to 7 days |
| `CancelInvitation`, `ChangeRole` | nothing |
| `Remove` | one older key, sealed with the new one, and the new one locked for every present member with a login and every open invitation, no more and no less. Earlier locks and older keys are kept, except those of the removed member and of closed invitations. `forget` deletes the member's record |
| `RenewKeys` | the same, without `forget` |
| `Found`, `Join` | refused here with 400; group 3 gives them their own address |

More refusals: 409 `out_of_date` when the entry, the version or the household key is not the one that follows; 400 when something of the table is missing or too much, or the path and the record name different members. The sender must be the author of the entry.

The third step in `STEPS` makes `invitation` and `member` again, which are still empty everywhere, and adds the tables for entries, locks, older keys and records. A record is not linked to `member`, as it stays after a removal without `forget`. The identifier of zeros is refused by the tables. A repeated change with the same entry succeeds without doing anything, since a device may not have received the first answer.

- [x] **Step 1: Write the failing tests**

```rust
async fn a_household_lives_through_the_addresses()
// real devices made with `core`: add, invite, join (stored directly), rename, mark away, remove, read again
async fn a_member_cannot_replace_the_households_settings()    // 403, nothing stored
async fn a_member_cannot_replace_another_members_record()     // 403, nothing stored
async fn devices_ignore_what_a_tampered_server_accepted()     // both of these, written with SQL
async fn a_member_invented_by_the_server_is_not_accepted()    // written with SQL: the list is refused
async fn no_name_is_ever_in_the_data_folder_or_the_log()      // every name and time zone used
async fn a_forgotten_member_leaves_no_record_behind()         // the sealed bytes are in no file
async fn a_removed_member_opens_nothing_new()                 // their secret and a copy of the folder
async fn an_open_link_gives_the_new_key_after_a_removal()
async fn of_two_changes_at_once_one_is_out_of_date()          // nothing of it is stored
async fn a_removal_that_forgets_someone_is_refused()          // one lock missing, one too many
async fn a_repeated_change_is_accepted_once()
fn data_of_the_second_version_is_upgraded()
async fn a_member_who_spoils_the_household_key_can_be_removed()   // everything older stays readable
```

`no_address_reveals_another_household` covers the new addresses. It now also gives each identifier *inside a body* to the server in turn, signed by a member of the first household.

- [x] **Step 2: See them fail.**
- [x] **Step 3: Implement.** The list is read again from storage inside the transaction, without checking old signatures a second time.
- [x] **Step 4: Break it on purpose:** take out the check on each address, and see a test fail each time. Undo.
- [x] **Step 5: See everything pass**, with `cargo xtask check`.
- [x] **Step 6: Commit** `feat(server): store signed changes and sealed records`

### Task 8: Threats, and how to report a weakness (OpenSpec 2.6)

**Files:**
- Create: `SECURITY.md`, `docs/security.md`
- Modify: `README.md`, `CONTRIBUTING.md` (a change that touches a promise in `docs/security.md` changes that page too)

`SECURITY.md` is short: report privately with GitHub's "Report a vulnerability", never in a public issue; what to include; which versions get fixes (the newest release, and `main` until there is one); what to expect, without promising delays that one volunteer cannot keep. The owner turns on "Private vulnerability reporting" in the settings, which this pull request says.

`docs/security.md` is for a reader who knows security but not this project, and is honest about what is not built yet:

1. What is protected, and what the server knows
2. Who might attack, one section each: a stranger, someone with a stolen link, a member with a modified app, a removed member, someone with a copy of the server's data or a backup, someone who controls the running server, someone with an unlocked or a locked device, someone who tampers with a library
3. For each: what they can do, what they cannot, what prevents it, and the test or the file where that can be checked
4. Known limits, without softening: the server delivers the app; an older state can be shown until `add-offline-sync`; a former manager together with a dishonest server; times and sizes; no independent review so far
5. The building blocks with their settings, and each stored form; what stands against quantum computers, including the connection to the server (Caddy and current browsers) and sign-in, and what does not
6. What is planned and not there yet, by the name of its OpenSpec change

- [x] **Step 1: Write both files.** Every protection names a test or a file that exists; a claim without one is moved to the limits or to what is planned.
- [x] **Step 2: Check each claim against the code,** by a reviewer who did not write it.
- [x] **Step 3: Commit** `docs: describe threats and how to report a weakness`

### Finish

- [x] Tick group 2 in `openspec/changes/add-households/tasks.md`, and validate OpenSpec.
- [x] Review the whole branch, fix, and update the pull request. One reviewer looks only at the encryption, as an attacker with the server in hand.
