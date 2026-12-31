# Tasks

## 1. Members and permissions

- [x] 1.1 Add households, members, accounts and invitations to storage; verify that upgrading an empty server from change 1 succeeds
- [x] 1.2 Add the permission function to `core`; verify it with a table of every role and action
- [x] 1.3 Limit every request to the caller's household; verify with a test that tries each address with the identifiers of a second household created by the test
- [x] 1.4 Add time zone, away status, removal and anonymising; verify each scenario, including the last manager; in the page, keep a day as year, month and day, never as a moment, and verify that it stays the same day in America and in Asia

## 2. Encryption

- [x] 2.1 Add the building blocks to `core`; verify each against published test values, natively and in the browser
- [x] 2.2 Add household and member keys, locking them to members, and new household keys; verify that a removed member's keys open old content and no new content
- [x] 2.3 Add unlocking by password, passkey and recovery code; verify each
- [x] 2.4 Add approval of a new device with the short code, confirmed on both devices; verify that a swapped public key produces different codes, and that a server cannot give a new device keys of its own
- [x] 2.5 Store household and member data as sealed, signed records, with names in a record of their own; verify with a test that searches the data folder and log for every name used, before and after deleting a member; add members by name here, keep the signed list of members and check it on the server and on every device; bring a new household key with each removal; refuse forbidden changes on the server, and verify that a device ignores them when the server does not; extend the isolation test to identifiers in a body; refuse the identifier of zeros, which stands for a badly written one
- [x] 2.6 Describe the threats, what protects against each and what does not, and how to report a weakness privately; verify each protection against a test or a file

## 3. First household and password sign-in

- [ ] 3.1 Load the encryption beside the screen, so that the first one never waits for it: used in full it takes about 119 kB of the 150 kB allowed for the shared program; verify the time to that screen. Settle the messages of setting up and signing in, and the form of user names; write a password the same way whatever keyboard typed its accents (NFC), and derive values from it without freezing the page; a password belongs to the user name it was set with, as typed on the device and never as the server spells it; verify that the password never appears in a request
- [ ] 3.2 Add password sign-in with delays after failures, and sessions with secure cookies and origin checks; verify identical answers for unknown and known accounts, that an ended session is refused at once, also when it ends while a request is still being sent, that a failing database is not taken for a missing session, and that a restored backup revives no session
- [ ] 3.3 Add first-run setup with the one-time code, which stores the founding of the household, its settings (name, time zone, first day of its weeks), the first manager's name and the locks of their keys together; verify that it works once, is refused without the code, and that nobody can register uninvited
- [ ] 3.4 Build the first start, the recovery code, sign-in and signing out in English and French; verify with browser tests on phone and desktop sizes, with a password manager, and that signing out leaves no household data on the device
- [ ] 3.5 Bring the page "What this server knows", `docs/security.md` and the hosting guide up to date with all of this; verify each statement of the page against a real data folder and log

## 4. Invitations and new devices

- [ ] 4.1 Store the change that joins or renews together with at least one new lock of the member's keys. Let whoever joins send their own name with it, since a name given by a manager counts only without a login. Let a link carry the last entry of the list that its maker knew; delete expired invitations whenever one is created. Build the screens to invite and to join in English and French; verify each scenario
- [ ] 4.2 Add the addresses that carry the approval of a device: each side belongs to one session, each message is taken once, requests are few and end after minutes. Build the approval so that a device takes part only on a tap, once for each, as the design says, and checks the household and the member's keys in the list before it writes anything; verify that 100 requests without a tap and a reload send nothing
- [ ] 4.3 Let a new device be unlocked with the recovery code; verify that it opens the content where the sign-in alone does not

## 5. Other ways to sign in

- [ ] 5.1 Add passkeys; verify adding, using and removing one with a simulated device, and one that signs in but cannot unlock
- [ ] 5.2 Add OpenID Connect; people with only a passkey or a home login need no password; verify against a test provider, including an uninvited person
- [ ] 5.3 Add reset links, with a kind of change in the list of members that gives someone new keys, and the server command; verify single use, expiry, the end of other sessions, and that the links of a removed manager stop working
- [ ] 5.4 Document sign-in options, the effect of changing the server address, and that backups and safety copies made earlier still hold the user names of removed members; verify the provider guide against one real provider

## 6. Accounts

- [ ] 6.1 Add profile changes with free colours, roles and the list of open invitations; verify each scenario, including the seventh member's colour
- [ ] 6.2 Add managing sign-in methods with confirmation after 10 minutes; offer new keys when a password or a recovery code may be known to someone else, with a new password, a new recovery code and new locks for every means that stays, and end every other session with the renewal, since a lost device could otherwise still replace records; verify changing a password, the last method, new keys, that a lost device can write nothing afterwards, and a session older than 10 minutes
- [ ] 6.3 Add deleting an account, with a kind of change in the list of members for leaving, after which another member's device makes the new household key; verify the cases of the last manager, also when only members without a login remain, and of the only member
- [ ] 6.4 Add the household export with its documented format; verify that it contains everything the household wrote, and no passwords, keys or links
- [ ] 6.5 Offer to check a new password against known leaks (Pwned Passwords): off until the server's owner turns it on, asked by the device itself and never through the server, with only the first 5 characters of the fingerprint and with padded answers; verify what is sent, that it is refused when found, and that a new password is still accepted when the service does not answer

## 7. Screens

- [ ] 7.1 Let a manager change the household's name, time zone and first day of the week. Build the members section with roles, shares, away status, invitations and members without a login; verify what a manager and another member can do
- [ ] 7.2 Build the account section with profile, sign-in methods, devices and settings; verify that language and format follow the account to a second device, and that the display does not; keep language, country and personal formats as one record, settle what the first sign-in on a device takes over and what "Same as device" means on a second device, and verify both
- [ ] 7.3 Update the page "What this server knows" with what accounts reveal and the limits of the encryption, in English and French; bring `docs/security.md` up to date with sign-in; verify each statement against a real data folder and log
- [ ] 7.4 Build what the design asks of the pages and no other task names: send missing older keys and cancel expired invitations without asking, warn before the last member who can read the past goes, and decide whether to go on after a restored backup. Say in the hosting guide what a restored backup undoes: removals, new keys and new recovery codes since then have to be made again. Verify each rule of "What a device keeps, and what the pages must do" in the design with a test against a dishonest server. Check the whole change against the OWASP lists for authentication and session management; record each point and fix what is missing
