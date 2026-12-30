# Design

## Context

Households are small (typically 2 to 8 members) and change little data, but devices can be offline for weeks. Some changes are reserved to managers. The shared crate from change 1 runs on every device; the server cannot read what it stores.

## Goals / Non-Goals

**Goals:**
- The interface always reads local data and never waits for the server
- Every device ends up with the same data
- Permissions hold even if a device is modified by its user
- The server learns nothing about the content

**Non-Goals:**
- Device-to-device sync without the server
- Merging text typed by two people into one field
- Creating accounts, signing in, or managing invitations offline: these need the server

## Decisions

### Changes are recorded as operations
A device stores operations such as "complete chore", "claim chore" or "set points to 3". Each has a unique identifier made on the device, its author, and the time it was made. Sending one twice has no further effect.

### The server numbers operations it cannot read
A device signs and encrypts each operation before sending it. The server checks that the author is a signed-in member and that the identifier is new, adds the time of arrival, and gives the operation the next number. Devices ask for everything after the last number they know.

### Every device replays the same log
Devices decrypt the operations and run them through `core` in number order. Since the input, the order and the code are the same, the result is the same. An operation that breaks a rule is skipped by every device in the same way; the author's device notices and explains why.

This is an ordered log with replay, not a conflict-free data type (CRDT).
- *Alternative:* a CRDT library. Rejected: its strength is merging without anyone who can put changes in order, and we have a server that can, without reading them. It guarantees that devices agree, not that a change was permitted, so roles and duplicate completions would need our own rules anyway. We borrow one idea: each detail of a chore is merged separately.
- *Alternative:* the server applies the rules. Rejected: it would have to read the content.
- *Alternative:* fully peer to peer, without a server. Not chosen for version 1: browsers cannot find each other without a server, phones pause apps in the background so two devices are rarely awake together, and invitations and notifications need something that is always on. The server is already reduced to a locked mailbox. Direct syncing between devices on the same network could be added later as an extra path for the same operations.

### Names stay out of the operations
Operations are never rewritten, so they refer to members only by number. Names, colours and settings stay in the sealed member records from `add-households`. The version of each record is noted in the operations, so that an old one cannot be passed off as current.

### Local result = numbered operations + waiting operations
The device applies its waiting operations on top of the numbered ones. When they come back with a number, the device rebuilds the result. A change that turned out not to be allowed therefore disappears cleanly.

### Conflict rules
| Situation | Result |
|---|---|
| Two managers edit different details of a chore | Both are kept |
| Two managers edit the same detail | The edit made later wins; both stay visible in the history |
| Two completions of the same occurrence | The earlier counts; see `chore-completion` |
| Edit to a chore that another manager retired | Applied; the chore stays retired |
| Completion of a retired chore | Kept in the history |

### Time of an edit
Device clocks can be wrong. Devices measure their difference from the server at each contact and correct for it. When replaying, a time later than the operation's arrival counts as the time of arrival.

### Permission depends on the number
Roles stand in the signed list of members, which has an order of its own. This change has to tie the two together: each operation names the last entry of the list that its author knew, as the parts of a record do, and the server gives both one sequence. An operation is allowed if its author had the role at that point in the order. A person who lost the manager role while offline therefore cannot apply edits that arrive afterwards, even if they made them earlier.

### Noticing a dishonest server
Each operation contains the last number its author knew and a fingerprint of everything up to it. If the server hides, reorders or removes operations, fingerprints stop matching and the app warns its members. The server can still delay operations; it cannot forge them.

### Size and history
An operation takes well under 1 KB if it is signed with Ed25519 alone, which this change has to settle: a signature that also resists quantum computers takes 3.4 kB. The operations are sealed with the household key, which such a computer does not break, so only members could forge them for one another. They are padded to fixed steps so that its size reveals little. Ten thousand operations, many years of a household, are a few megabytes, so a new device simply downloads the whole log. Shortening old history is left for later.

### Storage on the device
Data and waiting operations are kept in IndexedDB. The app asks the browser for persistent storage.

### When syncing happens
At start, after each change, when the connection returns, when the app comes back to the front, and through a live connection while open. Background syncing is used where the browser offers it but never relied upon: on iPhone, changes are sent when the app is next opened.

## Migration Plan

Servers that ran change 2 hold sealed records and no operations. At the first contact after the upgrade, a manager's device turns the current household records into the first operations; until then, other devices only read. The server's safety copy from the upgrade allows going back.

## Risks / Trade-offs

- [The browser clears its storage and unsent changes are lost] → Ask for persistent storage, encourage installation, show the number of waiting changes
- [Formats change over the years, and the server cannot convert what it cannot read] → Number the operation format; `core` can replay every format ever released, and a device that meets a newer one updates itself without dropping its queue
- [Household data stays readable on a lost device] → Ending the session removes data at the next contact; the documentation says to use a device lock
- [Hidden differences between devices, for example between versions] → Devices include a checksum of their result in operations; on a mismatch, the app replays the log and reports it to its members
