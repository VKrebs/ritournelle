# Tasks

## 1. Repository and build

- [x] 1.1 Create the Rust workspace (`core`, `server`) and the `web` project; verify that one documented command builds all three
- [x] 1.2 Compile `core` to WebAssembly and call one function from `web`; verify that a test gets the same result natively and in a browser
- [x] 1.3 Set up continuous checks for formatting, linting, tests and WebAssembly size; verify that a deliberate failure of each blocks a merge
- [x] 1.4 Add the AGPL-3.0 license and a contributor guide on what belongs in `core`, `server` and `web` and on writing tests first; verify that a new checkout builds by following it

## 2. Server and hosting

- [x] 2.1 Serve the built interface and a health address from the server; verify with an integration test
- [x] 2.2 Add the SQLite storage layer with ordered data upgrades and a copy taken first; verify success and failure cases with tests
- [x] 2.3 Add backup and restore commands with an optional passphrase; verify that a backup taken during writes restores on an empty server, and that a protected one is unreadable without its passphrase
- [x] 2.4 Build images for both processor types and a Docker example with a reverse proxy; verify a fresh installation on each
- [x] 2.5 Send the content security policy and keep personal data out of the log; verify that every screen contacts only the server, and that requests leave no address or secret in the log
- [x] 2.6 Document installation, HTTPS options, upgrades and backup; verify by following it from an empty machine
- [x] 2.7 Add commands that list and delete safety copies, and name the right commands in messages for each kind of installation; verify with tests, and in the container with the guide's own commands
- [ ] 2.8 Restrict both containers of the example; verify in the running example that each refuses what it does not need

## 3. Interface shell

- [ ] 3.1 Define the design tokens from design.md for blackboard and whiteboard, and serve both typefaces from the app; verify contrast, typefaces and text sizes with automated checks
- [ ] 3.2 Build navigation for the five areas; verify keyboard use and 360-pixel layout with browser tests
- [ ] 3.3 Add the display switch with "Same as device"; verify that the choice survives reopening and that the first paint already uses it
- [ ] 3.4 Make the app installable and cache its files; verify that it opens in under 2 seconds with the network slowed
- [ ] 3.5 Add installation guidance for iPhone, the HTTP warning, the About section and the page "What this server knows"; verify each with a browser test

## 4. Localization

- [ ] 4.1 Add translation loading with plural rules, in English and French; verify counts of 0, 1 and 2 in both
- [ ] 4.2 Add language and regional format settings, stored on the device until accounts exist; verify English with French and United States formats
- [ ] 4.3 Add checks for missing translations and hard-coded text; verify that both fail on deliberate mistakes
- [ ] 4.4 Add a test language with texts 40% longer; verify every screen at 360 pixels
- [ ] 4.5 Document how to contribute a language; verify by adding a temporary third language without code changes

## 5. Security before the first release

- [ ] 5.1 Check libraries and images for published weaknesses on every pull request and every week; verify with a library version that has a known one
- [ ] 5.2 Fix base images by their exact content and keep them updated; verify that a changed content is noticed
- [ ] 5.3 Publish signed images for both processor types with a list of contents, and document how to check one; verify with a published image, and with a changed one that must be refused
