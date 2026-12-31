# Design

## Context

The server is often reachable from the internet, run by one person, and has no email service. See proposal.md for motivation.

## Goals / Non-Goals

**Goals:**
- Safe defaults without configuration
- Members exist independently of accounts, so chores can be credited to anyone in the household

**Non-Goals:**
- Several households on one server; see `add-server-administration`. Storage names a household on every record so this can be added.
- Accounts that belong to several households. Storage keeps membership separate from accounts so this can be added, by lifting the rule that an account has one member.
- Two-step sign-in with passwords; passkeys cover the need

## Decisions

### Member and account are separate records
A member has a name, a share and a history. An account can be linked to a member. This allows adding someone before they have joined, and keeps history when an account is deleted.

### Sessions in secure cookies
Server-side sessions can be ended immediately, which signed tokens cannot. Changing requests also verify their origin. A session ends after 90 days without use, of which only the day is kept, and restoring a backup ends all of them. Signing in needs HTTPS, or the machine itself.

The member's keys are kept on the device as they are, in the browser's storage, since they will be needed without a connection. Whoever uses an unlocked device can read the household.
- *Alternative:* long-lived signed tokens. Rejected because they cannot be revoked reliably.

### Passwords
The device derives values with Argon2id and the server hashes what it receives again (see End-to-end encryption). Require at least 16 characters, refuse common passwords, and slow down repeated failures for each user name, whether it exists or not. Network addresses do not count: behind a proxy all visitors share one, or have one that a header claims.

### End-to-end encryption
The server stores household content it cannot read. This has to come before the first household data exists: adding it later would mean re-encrypting everything and changing every sign-in method.

**Keys**
- *Household key:* random, 256 bits, made on the first manager's device. It encrypts content. A new one is made whenever someone loses access; older ones stay available to read older content.
- *Member keys:* each member with a login has a key pair for signing changes and one for receiving keys. The household key is locked to each member's public key.
- *Unlocking:* a member's private keys are stored on the server, locked separately by each means they have: password, passkey, recovery code.

**Names are kept apart from everything else:** a member's name, colour, language and format are one sealed record per member, replaced as a whole. All other content refers to a member only by a random number. Deleting the record therefore removes the name everywhere, even though the later list of changes (`add-offline-sync`) is never rewritten.

**Until change 3:** household and member data are sealed records signed by the member who wrote them, each with a version number, and changing them needs a connection. `add-offline-sync` turns these records into the first entries of its list.

**List of members:** a list of signed changes from the founding of the household on: who was added, invited, joined, given a role or removed, with public keys. Each names the one before it by fingerprint. It is signed but not sealed, since it holds only what the server may know, so the server and every device check it with the same code. Links and locked member keys carry the fingerprint of the first change, so that nobody can be shown another household.

**When the household key changes:** whenever someone, or a link, must no longer open what comes next: a removal, a renewal of keys, a cancelled or used invitation, a manager who becomes a plain member. With the new key come the older ones that its author has, sealed so that whoever holds the newest key can read everything: nobody can cut the household off from what it wrote. The end of an invitation is signed, so that devices stop locking keys to it.

**What a device keeps, and what the pages must do:**
- Keep the checked list. Take a new one only if it goes on from there; otherwise stop and warn.
- Sign one change for each place in the list. Store it before sending, send the same bytes again after an error, and write another only after seeing a different one in that place. Use a new household key for each attempt.
- Remember the highest version and key number seen for each record, refuse a lower one, and notice a record that is missing.
- Send what is missing when the newest household key does not lead to everything that the device can read, without asking, and warn before a member goes who may be the last to have it.
- Stop only for a list that does not go on from the known one. For a record from another list, or one that cannot be read, go on and say whose it is: a single member can cause that.
- Say that a restored backup looks the same as a dishonest server. Start again from an older list only when a person decides so, with a password or recovery code of that time, after showing which members and changes go or come back.
- Lock the member's keys again, with the last known entry of the list, whenever the password is typed or the passkey is used.
- After `wrong_time`, say that the clock of the device or of the server may be wrong. Never take the server's time to decide which links have ended.
- Show an invitation whose lock the server no longer has as one to make again.
- On a manager's device, cancel invitations that have expired, without asking: only that brings a new household key.
- Write nothing before the household, the member's own keys in the list, and the announced household key were checked.
- Replace what cannot be read only after saying what is lost.
- Take the user name as typed, the work for a new password from the device itself, and the passkey's input from the app, never from the server.

**Who wrote what:** inside a sealed record, each part (settings, profile, absence) is signed by who wrote it. The server sees only whether a record is the household's or a member's, and refuses what that already forbids.

**Quantum computers:** content copied today could be opened years later, so what they could break is doubled from the start: X25519 with ML-KEM-768 (X-Wing) for receiving keys, Ed25519 with ML-DSA-65 for signatures. Both have to be broken. The new libraries have not been audited, and today's methods still hold if one of them is weak.

**Building blocks:** XChaCha20-Poly1305 for content, Argon2id for passwords, HKDF-SHA-256 to derive keys for different uses. Keys are locked to a public key with HPKE (RFC 9180). All come from the RustCrypto family or its neighbours, audited where possible, run in `core`, and are never written by hand.

**Password:** the device turns it into two unrelated values. One proves the identity to the server, which hashes it again; the other unlocks the member's keys and never leaves the device. The check against common passwords therefore happens on the device.

**Passkey:** the PRF extension yields an unlocking key where the device and passkey provider support it. Elsewhere, a passkey signs in but does not unlock.

**Approving a device:** the new device commits to its key before it sees anything of the known one, and both show 6 digits made from everything exchanged. Whoever stands between them has one chance in a million *for each exchange that a device takes part in*. A server could start as many as it likes, so the limit lies with the devices: one tap for each exchange on either side, one open at a time, never by itself, on a reload or as a retry, dropped after a few minutes by the device's own clock. The server's own limits (a request belongs to the session that made it, the first known device to answer owns the other side, each message is accepted once, few requests for each member) protect only against outsiders.

**Home login system:** it proves identity only. A new device is unlocked by approval or recovery code.

**Links:** the secret after the `#` locks a copy of the household key that the server keeps until the link is used or expires.

**Authentic public keys:** public keys are part of the household's signed records. Devices never lock a new household key to a public key that only the server claims.

**What it does not cover:** the server delivers the app, so an operator who alters it could steal keys. Releases are published with checksums and can be rebuilt and compared. Native apps or a browser extension could close the gap later.

- *Alternative:* encrypt only the disk and backups. Rejected: anyone with access to the running server reads everything.
- *Alternative:* a messaging group protocol such as MLS. Rejected for now: it is built for large, fast-changing groups; a household changes members a few times a year.

### Links instead of email
Invitations and resets are random secrets in links. Only a hash or a public key made from the secret is stored, so a copy of the database does not contain usable links. The secret is placed after the `#` in the address, which keeps it out of server and proxy logs.

### Permissions
"Can this member do this?" is one function in `core`, applied by every device to every change. The server applies it too, as far as it can see: it checks each change against the signed list of members, and who may replace which record. Its own tables follow that list and decide nothing.

## Risks / Trade-offs

- [Passkeys are tied to the server's address and stop working if it changes] → Warn in the hosting guide and require another way to sign in before a password can be removed
- [The only manager loses access] → Provide a server command that creates a reset link. It restores sign-in, not the content: that takes a recovery code or another member
- [Forgetting everything means losing the data] → Recovery code with confirmation, a reminder while a member has a single way to unlock, and export
- [Mistakes in encryption are invisible] → Published test values for every building block, an outside review before the public service
- [A login system links the wrong person] → Link only from a signed-in session or an invitation, never by matching email addresses
