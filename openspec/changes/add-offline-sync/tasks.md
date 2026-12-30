# Tasks

## 1. Operations in the shared crate

- [ ] 1.1 Define the numbered operation format: identifier, author, corrected time, fingerprint, signature and encryption; verify that it reads back unchanged natively and in the browser, and that any altered byte is refused
- [ ] 1.2 Add functions that check and apply an operation, starting with household and member edits; verify each conflict rule in the design with a test
- [ ] 1.3 Add randomised tests in which several devices make changes and sync in random order; verify that 10,000 runs end with identical data

## 2. Server

- [ ] 2.1 Store encrypted operations in sequence; verify that repeating one changes nothing and that the server has no way to read them
- [ ] 2.2 Turn the records of change 2 into the first operations; verify with a data folder made by change 2, including a second manager who connects at the same moment
- [ ] 2.3 Add addresses for sending and fetching changes; verify that removed members and ended sessions are refused
- [ ] 2.4 Keep the checked list of members in memory, and send only what follows the entry that a device already has, also of the older household keys, of which each member can store one for each pair; verify that a household with a very long list, or a member who stores as many keys as allowed, does not slow the others down
- [ ] 2.5 Add live updates to open devices; verify delivery within 5 seconds and recovery after a dropped connection
- [ ] 2.6 Measure 50 simulated households syncing on a small server; record the results and verify that no request takes longer than 1 second

## 3. Device

- [ ] 3.1 Store confirmed data and waiting operations on the device; verify that both survive closing the browser
- [ ] 3.2 Rebuild the displayed result after confirmations and refusals; verify that a refused change disappears and its reason appears
- [ ] 3.3 Trigger syncing at each moment listed in the design; verify with the network switched off and on; also look for a new version of the app when an installed one is brought back to the front, and verify that it arrives without closing it
- [ ] 3.4 Show offline state, waiting changes and replaced edits in English and French; verify with browser tests
- [ ] 3.5 Remove local data when a session has ended; verify on the next contact
- [ ] 3.6 Test on a real iPhone and Android phone, installed, in flight mode; verify that changes made offline arrive after reopening

## 4. Safety net

- [ ] 4.1 Compare checksums and fingerprints after syncing; verify with a test server that hides, reorders, alters and forgets changes
- [ ] 4.2 Keep a recorded log of every released format and replay it in the tests; verify that no waiting change is lost during an update
- [ ] 4.3 Update the page "What this server knows" with what syncing reveals, in English and French; verify each statement against a real data folder
- [ ] 4.4 Document the sync rules for contributors; verify that every rule links to its test
