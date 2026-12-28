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
- [x] 2.8 Restrict both containers of the example; verify in the running example that each refuses what it does not need

## 3. Interface shell

- [x] 3.1 Load English and French texts from one file per language, with plural rules, and refuse missing translations and hard-coded texts with automated checks; verify counts of 0, 1 and 2 in both languages, and that each check fails on a deliberate mistake
- [x] 3.2 Define the design tokens from design.md for blackboard and whiteboard, serve both typefaces from the app, and give each component its own style file; verify contrast, typefaces and text sizes, and that a style outside these rules is refused
- [x] 3.3 Build navigation for the five areas; verify keyboard use and 360-pixel layout with browser tests
- [x] 3.4 Add the display switch with "Same as device"; verify that the choice survives reopening and that the first paint already uses it
- [x] 3.5 Make the app installable and cache its files; verify that it opens in under 2 seconds with the network slowed
- [x] 3.6 Add installation guidance for iPhone, the HTTP warning, the About section and the page "What this server knows"; verify each with a browser test

## 4. Localization

- [x] 4.1 Add language and regional format settings, stored on the device until accounts exist, and show today's date in the header; verify English with French and United States formats, and a personal first day of the week
- [x] 4.2 Add a test language with texts 40% longer; verify every screen at 360 pixels
- [x] 4.3 Document how to contribute a language; verify by adding a temporary third language without code changes

## 5. Security and licences before the first release

- [ ] 5.1 Check libraries and images for published weaknesses on every pull request and every week; verify with a library version that has a known one
- [ ] 5.2 Fix base images by their exact content and keep them updated; verify that a changed content is noticed
- [ ] 5.3 Publish signed images for both processor types with a list of contents, and document how to check one; verify with a published image, and with a changed one that must be refused
- [ ] 5.4 Ship the licence texts of every library and typeface with the app and the image; verify that a part without one is refused
- [ ] 5.5 Try the app on a real iPhone and a real Android phone over HTTPS: installing, the icon, the navigation above the phone's own bar, opening in flight mode, and an upgrade; record what was seen
- [ ] 5.6 Show English where a contributed language lacks a text, and require only English and French of each contribution; list what each language lacks, update the guide, and verify with a temporary third language that lacks one text, plurals and screen readers included
