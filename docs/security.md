# What Ritournelle protects, and what it does not

This page is for people who want to judge Ritournelle before they trust it. It says who might attack, what stops them, where you can check that, and what nothing stops. To report a weakness, see [SECURITY.md](../SECURITY.md).

**Nobody can sign in yet.** The encryption is written and tested, but the app does not use it: there are no accounts, and nothing that you enter leaves your device. Everything below about households describes the shared rules and the server as their tests run them. [What the promises still depend on](#what-the-promises-still-depend-on) says what is missing.

## In short, if you run a server for your family

This is how it is meant to be once people can sign in:

- **What your household writes is sealed on its members' devices.** The server keeps it and cannot read it. Someone who steals the server's disk cannot either, unless they also guess a member's password, or have an open invitation link or a recovery code. An old one still opens copies made in its time.
- **The server does know some things:** who has an account, how many members there are, who is a manager, and when something changes.
- **You have to trust whoever runs the server, all the same.** The server also delivers the app. Whoever controls it could deliver a changed app that gives the keys away. If you run it yourself, that is you.
- **Removing someone protects what is written afterwards.** What they could read before, they may have kept.
- **An invitation link lets in whoever holds it.** Send it in a way that you trust.
- **If every device, password, passkey and recovery code of the household is lost, so is the content.** Nobody can open it for you.
- **Nobody outside the project has reviewed this.** The newest libraries in it were never audited.

## What the promises still depend on

| Part | Today |
|---|---|
| Sealing, signing, the list of members, the records, unlocking, approving a device | In `crates/core/src`, tested there |
| Taking and giving out sealed data, refusing forbidden changes | In `crates/server/src`, tested with devices made by the tests |
| The same building blocks in a browser | Checked in Chromium by `web/e2e/vectors.spec.ts`, in a build that is not the app |
| Accounts, passwords, passkeys, sessions, using an invitation, storing the locks of a member's keys | Not there: groups 3 to 5 of [`add-households`](../openspec/changes/add-households/tasks.md) |
| The screens, and everything that a device has to remember, compare, limit or warn about | Not there: groups 3 to 5 |

The rules in the last row matter. The code can tell that a list is older than the one a device knew, but only an app that keeps the known list can ask. These duties are listed in the [design](../openspec/changes/add-households/design.md), under "What a device keeps, and what the pages must do".

**How to check a claim.** Names in the column "Check" are tests, or files. To find a test: `git grep "fn a_removed_member_opens_nothing_new"`. `cargo xtask check` runs them all.

## What is protected, and what the server knows

Sealed, for members only: the names of members, who is away, and the household's time zone. Chores and everything else that a household writes will be sealed too, when they exist.

What the server can read or work out, once people can sign in:

| It knows | Because |
|---|---|
| User names, which member each belongs to, how they sign in and on which devices | It has to let people in |
| How many members there are, who has a login, who is a manager | The list of members is signed but not sealed, so that the server can check it (`roster.rs`) |
| Every change to that list since the founding, who made it, and when it arrived | It keeps all of them |
| Public keys; open invitations, by whom, for which member, and when they end | They are in the list |
| Who sealed older household keys again, and which | It keeps those of each member, as it cannot tell which are right |
| Whose record changes and who sends the change, how often, and a size in steps of 8 KiB, up to 32 KiB | It stores the records. It sees when each arrives |
| That a manager who changes the record of someone with a login marks them as away or back | A manager may change nothing else there |
| That a manager who changes the household's record changes its time zone | Nothing else is in it yet |
| When the server was set up, and when the household and each account were made | It stores these times |
| Network address, browser and language of each device, when it asks and for what | They come with each request. The server does not write down who asked, unless you set its log to [show what libraries do](hosting.md#the-log). A proxy of your own may keep a list |

It is not to ask for a real name, an email address or a phone number. The page **What this server knows** in the app describes the version that you have open. Today it can truly say that the server reads nothing about your household, as there are no accounts.

## Who might attack

### A stranger on the internet

They can open the page, and see that a server is there and which version it runs. With the setup of the hosting guide, its address is in public lists for good. They can send as many requests as they like: nothing limits that yet, and guarding against guessed passwords comes with sign-in (group 3). Without HTTPS, anyone on the way can read and change everything, the app included; the [hosting guide](hosting.md) sets HTTPS up.

| They cannot | Because | Check |
|---|---|---|
| Get an answer about a household | Every address for members asks who is calling before it reads the rest. Today it answers nobody | `no_address_answers_without_a_caller`, `the_running_program_takes_only_the_cookie_of_a_session` |
| Reach another household with an account in one | Each request is held to the caller's household | `no_address_reveals_another_household`, `what_is_done_in_one_household_stays_there` |
| Hold connections open without sending a request, or without reading the answer | They are closed after 10 seconds (`HEADER_TIME` in `web.rs`), and after 2 minutes in which there was no room for more of the answer (`PATIENCE`). What comes with a request has 10 seconds to arrive, and 60 from a member (`api.rs`) | `half_a_request_line_is_disconnected`, `an_idle_connection_is_disconnected`, `a_client_that_reads_nothing_is_disconnected`, `a_body_has_to_arrive_in_time` |
| Run a script of their own in the page, or have it load or fetch anything from another site, by slipping something into it | The browser is told to take scripts and everything else from this server only. **It can still be led to another address, and what stands in that address goes with it** | `every_answer_is_protected`, `web/e2e/privacy.spec.ts` |

### Someone with a stolen invitation link

If they come first, they join in the place of the person invited, as a plain member, and read everything, until a manager removes them. If they also have a copy of the server's data, they can read what was written until the link was closed, and nobody notices.

| They cannot | Because | Check |
|---|---|---|
| Use a link twice, or after it was cancelled | The signed list closes it | `a_link_works_once`, `a_cancelled_link_does_not_work` |
| Use it for more than 7 days | Its end is signed, and the server refuses later ones, give or take an hour between clocks | `a_link_ends_within_7_days_by_the_clock_of_the_server`, `an_expired_link_lets_nobody_in` |
| Read what is written after someone else used it, or after it was cancelled, even with a copy of the server's data | Closing it brings a new household key | `a_closed_link_opens_nothing_new` |
| Take over a member who has a login | An invitation gives keys only to someone new, or to someone without a login | `an_invitation_never_replaces_the_keys_of_a_member` |

**An expired link is closed only by the next new household key.** Until then, with a copy of the server's data, it opens what is being written. A manager's device is to cancel it by itself (group 7).

### A member with a changed app

A member reads everything and can pass it on. Nothing prevents that. A manager can also remove any other member, managers included.

| They cannot | Because | Check |
|---|---|---|
| Do what only a manager may | The server refuses it. If it does not, devices take no list that breaks the rule, and leave out such a part of a record | `every_forbidden_change_is_refused`, `a_member_cannot_replace_the_households_settings`, `devices_ignore_what_a_tampered_server_accepted` |
| Write in another member's name | Each part of a record, and each change of the list, is signed by its author | `a_part_is_worth_nothing_with_anything_changed`, `a_change_signed_by_someone_else_is_refused` |
| Cut others off from what they could read | Devices use every key that opens. Whoever still has the earlier keys can lead the others to them again, at once or with the next new key, up to 50 keys at a time | `nobody_cuts_a_household_off_from_its_past`, `a_device_mends_what_someone_sealed_falsely`, `what_does_not_fit_is_mended_in_several_steps` |
| Prevent their own removal by bringing a useless household key | Whoever removes them brings a new one | `a_member_who_spoils_the_household_key_can_be_removed` |
| Make the list of members grow without end | One member can renew their keys 5 times in 24 hours and 30 times in 365 days. Adding, inviting and making managers count together for the household: 100 in 24 hours, 1000 in 365 days | `nobody_renews_their_keys_without_end`, `a_household_does_not_grow_by_more_than_1000_in_a_year` |
| Use up a limit to prevent removals | What closes something is never limited | `a_household_does_not_grow_without_end_but_can_always_close_things` |

What they can still do:

- **Stop others from writing for a while,** by bringing a useless household key, up to 5 times a day, and a manager more often. Any other member with a login ends it by renewing their keys, and a manager by removing the culprit. Nothing is lost.
- **Spoil the way to earlier keys** for people who come later. Any member who still has these keys can mend it (`Opened::mend` in `wire.rs`), and the app is to do so by itself (group 7). It has to happen before the last one who has them goes (`what_someone_spoilt_is_mended_before_the_last_who_could_goes`). Otherwise, those who came later never read what was written before.
- **Cause a false alarm:** what they write can claim to come from another list of members. The app can say whose signature it is, so that the others can compare. It must go on all the same.
- **As a manager, spoil the record of any member:** put rubbish in its place, drop the name from it, or put back an older name which that member signed. The server cannot see it. Devices tell only that rubbish cannot be read (`record.rs`).
- **As a manager, use up the 1000 changes of a year.** Until they are over, nobody can add, invite or make a manager. Removing people and renewing keys go on.

### A removed member

They keep what they could read, on their devices or in a copy. Together with whoever controls the server, any former member can do more, and a former manager most: see [below](#someone-who-controls-the-running-server).

| They cannot | Because | Check |
|---|---|---|
| Read what is written later, even with all that the server has | Every removal brings a new household key, which is not locked for them | `a_removed_member_opens_nothing_new`, `a_removal_without_a_new_key_is_refused` |
| Change anything, with an honest server | The list says that they are gone | `a_removed_member_can_do_nothing_and_cannot_be_changed` |
| Come back with a link that they made | Their open links end with them, and also when they only lose the manager's role | `the_link_of_who_is_no_manager_any_more_stops_working` |

The server deletes their user name and their locks from its data, and their record if the manager asks for that (`a_removed_members_user_name_and_locks_are_in_no_file`, `a_forgotten_member_leaves_no_record_behind`). What stays: a random number that stands for them, their public keys, every change of the list that they made or that was about them, which older keys they sent, and their sealed record if the manager did not ask to delete it. Backups and safety copies made earlier still hold everything.

### Someone with a copy of the server's data, or a backup

They learn everything in the table of what the server knows, except network addresses, browsers and languages, when devices asked, and who sent each record. For when a record last changed, they learn only a span: which household key was in use. Two copies from different days tell more. Once passwords exist, they can also try passwords against the stored locks, as fast as their machines allow: see [Limits](#passwords-and-codes).

| They cannot | Because | Check |
|---|---|---|
| Read names, absences or settings | They are sealed with a key that the server never gets, and an absence does not show in the size | `no_secret_is_in_the_data_folder_or_the_log`, `records_of_the_same_step_have_the_same_size` |
| Use an open invitation | The server has only a public key made from the link's secret | `Invite` in `roster/entry.rs`, `nobody_joins_without_the_link` |
| Find deleted locks in the data folder | What is deleted is overwritten in the files. If a backup is running just then, the server tries again every hour. A disk, or snapshots of it, may keep older versions | `a_cancelled_or_expired_link_leaves_no_lock_behind`, `what_could_not_be_cleared_is_cleared_later` |
| Open a backup made with a passphrase, if they cannot guess it | It is encrypted in the age format, and each guess costs 128 MiB of memory | `a_protected_backup_shows_nothing_without_its_passphrase` |

A backup without a passphrase, and every safety copy, is as readable as the data folder itself. On Linux and macOS, other users of the machine cannot read the data folder (`other_users_cannot_read_the_data`).

### Someone who controls the running server

That is the owner, a hosting company, a service that adds HTTPS in front of the server, or an intruder. **They can deliver a changed app, and then nothing on this page holds.** The rest of this section is about a dishonest server with an honest app on the devices.

| They cannot | Because | Check |
|---|---|---|
| Read what a household writes | As above | `no_secret_is_in_the_data_folder_or_the_log` |
| Invent a member, or slip in a key of their own | Devices check every signature since the founding, and take only a household key that the list announces | `a_member_invented_by_the_server_is_not_accepted`, `a_change_signed_by_someone_else_is_refused`, `a_key_that_the_list_does_not_announce_is_refused` |
| Change, drop or swap a change inside the list | Each one names the one before by its fingerprint | `a_list_with_an_entry_changed_removed_or_swapped_is_refused`, `a_false_value_in_any_field_is_refused_though_signed_rightly` |
| Lead a device back to an older list | It takes only a list that goes on from the one it knew | `a_device_takes_no_list_that_is_not_right` |
| Show a new device a list older than its keys | The keys come with the last change known when they were locked | `a_new_device_is_not_shown_a_list_from_before_a_removal` |
| Alter a record, or give it out as another | It is sealed for its household, place, version and key | `a_record_given_for_another_slot_version_or_household_is_unreadable` |
| Open a member's keys with what a password sends to the server | The device makes two separate values from the password. One stays | `the_proof_does_not_unlock` |
| Ask for so little work that the password is easily guessed | The device refuses less than its own minimum | `work_that_a_server_made_too_easy_is_refused` |
| Step between two devices during an approval, except by luck | The new device is bound to its key before it sees anything of the other. Then both show 6 digits made from all that they exchanged, and the person confirms on both | `a_new_device_cannot_change_its_key_after_message_one`, `a_dishonest_server_between_the_devices_shows_two_codes`, `a_server_that_plays_the_known_device_gets_nothing_without_a_confirmation` |

What they can still do:

- **Hold things back, or spoil them:** the newest changes, or a record. A device can tell that a record is missing or cannot be read, but not whose fault it is.
- **Give out an older record.** Nothing tells yet: that comes with `add-offline-sync`.
- **Keep two devices on two different lists.** When one reads what the other wrote, the app can name the member who signed for another list (`a_part_from_another_list_is_told_apart`). A record sealed with a later key than the list announces also shows it, without a name (`a_record_newer_than_the_list_is_not_written_over_without_a_word`). But once both lists have had a new household key, it shows only as a record that cannot be read. If one device is only held back, the other sees nothing unusual.
- **Keep what they were asked to delete,** and let a link be used after its end. Alone, they cannot give that link a later key.
- **Claim that something was made by a newer version,** to stop a device. The right answer is never to get the app from somewhere else.
- **Watch** who changes something, when, and roughly how much.

And together with others:

- **With a former manager:** date a change of a record back to when they had the right. Nobody can tell. The same goes for any former member and what they were allowed to write.
- **With anyone who has the household key:** put rubbish in the place of a record, or drop older parts of it, such as an absence, as long as its newest part stays.
- **With a dishonest manager:** keep a link open for years. It ends when someone uses or cancels it, or when that manager loses the role, is removed or renews their keys.

### Someone with a member's device

**Unlocked,** it shows them everything, and they can act as that member. They can even renew the member's keys first and lock the member out. If that was the only manager, nobody can repair it.

**Locked,** it is protected by the device's own lock and storage encryption, and by nothing of ours. How the app will keep keys on a device is not built.

After the member has renewed their keys from another device, the lost one can no longer change the list of members (`a_lost_device_can_change_nothing_any_more`), its links stop working (`the_links_of_a_lost_device_stop_working`), and the new household key is locked only for the new keys (`lock_for_holders` in `making.rs`). **As long as it is still signed in, it can put rubbish in the place of the records that the member may write,** and for a manager that is every record. So renewing keys is also to end all other sessions (group 6). What was on the device stays readable.

### Someone who tampers with a library

A library that is part of the app or the server can do whatever these can. We make that harder, and cannot rule it out:

- `Cargo.lock` and `web/package-lock.json` fix the version and the checksum of every library, and the build uses only these (`xtask/src/main.rs`). The GitHub actions that the checks use are fixed by commit (`.github/workflows/checks.yml`).
- The building blocks must give the published values, natively (`every_published_value_is_reproduced`) and in a browser (`web/e2e/vectors.spec.ts`). That finds mistakes, not a hidden back door.
- One file, `crates/core/src/crypto.rs`, uses the libraries that encrypt what a household writes. Our own code may not use `unsafe` Rust (`Cargo.toml`).

The base images in `Dockerfile` and `compose.yaml` are named by version, not by checksum. The packages that the build adds to them are named without a version. `wasm-bindgen`, the tool that writes part of the app, is fixed by version only. No check looks for known weaknesses in libraries.

## Known limits

### Trust in the app and the project

- The server delivers the app, also to devices on which it is installed: that is how updates arrive. The way out is to build it yourself and run your own server.
- There is no release yet, and nothing that lets you compare the app that you get with the source.
- No one outside the project has reviewed the design or the code. The libraries for ML-KEM, X-Wing and ML-DSA say themselves that they were never independently audited. The one for HPKE had a review by Cloudflare, of an older version, and no paid audit.
- Wiping secrets from memory is best effort, above all in a browser.

### Passwords and codes

- Only its length and the work of each guess protect a password against someone who has the server's data. The work is 64 MiB of memory and 3 passes for each guess. The rule of at least 16 characters comes with group 3.
- A dishonest server can prepare a table of guesses for one user name in advance. It can also pass on what it receives at sign-in to another Ritournelle server, if someone uses the same user name and password there.
- **An old password, passkey or recovery code still opens an old copy of the server's data, for ever.** Changing it does not undo that. New keys do, for what is written afterwards.
- A device that unlocks with a password, passkey or recovery code can be shown a list of members as old as that lock.
- With each approval of a device that a person takes part in, a dishonest server has one chance in a million. Only the devices can limit the number of tries, and that part is not built.

### Backups and clocks

- A restored backup brings back removed members, and the passwords and recovery codes of its time. To a device it looks like a dishonest server, so an app that knows a newer list refuses it. Letting a person decide to go on from the older one belongs to group 7.
- If the server's clock is far ahead, even for a moment, it deletes the locks of open links. They stop working until the next new household key, which is locked for them again if they have not ended. A manager can also make new ones.
- If a device's clock is wrong by more than an hour, the server may refuse its invitations and removals. It says that a clock is wrong, not which one.

### What a device can and cannot tell

- "Cannot be read" can mean damage, a changed app, or a dishonest server. Often a device cannot tell which.
- At most 200 members with a login and open invitations fit into one household (`a_household_has_room_for_200_who_get_its_key`).

## Building blocks

None of this is our own cryptography. The settings are in `crypto.rs`, `unlock.rs` and `approval.rs`.

| Use | Method | Setting |
|---|---|---|
| Sealing content | XChaCha20-Poly1305 | 256-bit key, a random number of 24 bytes each time |
| Locking a key for a member or a link | HPKE with X-Wing (X25519 and ML-KEM-768 together), HKDF-SHA-256, ChaCha20-Poly1305 | Public key of 1216 bytes |
| Signing | Ed25519 and ML-DSA-65; both must fit | Public key of 1984 bytes, signature of 3373 bytes |
| Making keys for each use | HKDF-SHA-256 | Every use has its own label |
| Fingerprints | SHA-256 | 256 bits |
| Passwords | Argon2id | 64 MiB, 3 passes. A device accepts at most four times each |
| Recovery code | Random | 128 bits, written as 28 letters and digits; the last 2 find typing mistakes |
| Approving a device | A fingerprint of the new device's key first, then 6 digits | One chance in a million for each exchange |

Every sealed, locked or signed form, and every message about a household, begins with a format number, now 1. Tests hold stored bytes of each form (`stored_forms_still_open`, `a_lock_keeps_its_stored_form_for_each_means`, `messages_have_a_form_that_never_changes`).

| Stored form | Sealed or signed | Size | File |
|---|---|---|---|
| Change of the list of members | Signed by its author; joining and renewing keys need a second signature | Depends on the change | `roster/entry.rs` |
| Record of the household or of a member | Sealed; each part inside is signed by who wrote it | 8 to 32 KiB, in steps of 8 | `record.rs` |
| Household key, locked for one member or link | Locked | 1169 bytes | `keys.rs` |
| Older household key | Sealed with a later one | 73 bytes | `keys.rs` |
| A member's keys, for a password, a passkey or a recovery code | Sealed | 173 bytes; the server stores none yet | `unlock.rs` |

### Quantum computers

No quantum computer can break today's methods yet. But someone could copy data now and open it years later. So this is a precaution, taken from the start, as changing it later would mean locking everything again.

| | Protected? |
|---|---|
| Sealed content | Yes. Such computers are not known to break 256-bit keys |
| Household keys, locked for members and links | Yes: X25519 and ML-KEM-768 together. An attacker has to break both (`both_halves_of_a_lock_count`) |
| Signatures of the list and of the records | Yes: Ed25519 and ML-DSA-65 together. An attacker has to forge both (`both_signatures_must_fit`) |
| Recovery code | Less than the rest: it has 128 bits, not 256 |
| Passkeys at sign-in | No. Devices and browsers choose their methods |
| The connection to the server | It depends on the browser and the proxy. Current browsers and the Caddy 2.11 of `compose.yaml` can agree on keys in a resistant way, but we do not test that, and your own proxy may not. Certificates are not resistant |

The new methods are young. That is why today's stand beside them: if a new one turns out weak, the old one still holds.

## Planned, and not there yet

| What | Change |
|---|---|
| The first household, sign-in with a password and delays after failures, sessions | `add-households`, group 3 |
| Using invitations, approving a device, with limits on tries, unlocking with a recovery code | `add-households`, group 4 |
| Passkeys, a home login system, reset links | `add-households`, group 5 |
| New keys when a password or code may be known to someone else, which also end all other sessions. A check of new passwords against known leaks, off by default: the service gets the first 5 characters of a fingerprint of the password, and the device's network address | `add-households`, group 6 |
| Mending earlier keys, cancelling expired links, going on after a restored backup; tests of what the pages must do against a dishonest server | `add-households`, group 7 |
| Noticing records that are held back or older; working without a connection | `add-offline-sync` |
| Reminders and a calendar feed. The feed is the one feature that will give the server readable content, and only for members who turn it on. For members who turn notifications on, the server learns on which days, and at what time, they have something to do | `add-reminders` |
| An outside review, before any public service. Releases with checksums that others can rebuild and compare | Named in the design of `add-households`; no task has them yet |
