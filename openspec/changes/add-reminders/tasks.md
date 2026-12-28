# Tasks

## 1. Daily summary

- [ ] 1.1 Add a function to `core` that builds a member's summary for a date; verify every scenario on contents, silence and early notice
- [ ] 1.2 Create and store the server's notification keys, and include them in backups; verify that devices still receive notifications after a restore
- [ ] 1.3 Prepare and encrypt summaries on devices for 60 days, and replace them after each sync; verify that the server cannot read them, that free days have none, and that members without notifications have none
- [ ] 1.4 Add the timed job with its sending record; verify time zones, the change to summer time, a restart and a 3-hour delay using a simulated clock
- [ ] 1.5 Send encrypted notifications and remove expired devices; verify against a test service; keep the language and the formats where the service worker can read them, and verify a notification while the app is closed
- [ ] 1.6 Build the settings with explanation, time, discreet mode, state per device and test; verify in English and French, including the iPhone guidance
- [ ] 1.7 Update the page "What this server knows" for notifications and the calendar feed, in English and French; verify each statement with both turned on and off
- [ ] 1.8 Receive a summary on a real iPhone, Android phone and computer; verify that each arrives once and opens Today

## 2. Calendar feed

- [ ] 2.1 Produce the feed on the member's device from the due and expected dates in `core`; verify with a calendar format checker, including names with accents and commas
- [ ] 2.2 Add the private address with replacing and turning off; verify that old addresses are refused and that addresses never appear in the server log
- [ ] 2.3 Build the settings with confirmation, contents and warnings; verify that nothing readable exists on the server before turning it on and after turning it off, and the warning for home network addresses
- [ ] 2.4 Subscribe from Google Calendar, Apple Calendar and Outlook; verify that a completed chore moves without duplicates, and record how long each takes to refresh
- [ ] 2.5 Document reminders for self-hosters, including the outgoing connections needed; verify by following the guide on a fresh server
