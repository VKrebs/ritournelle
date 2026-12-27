# Spec Delta

## Purpose

Keeps what the server and other companies can learn about a household to the minimum, and tells people plainly what remains visible.

## ADDED Requirements

### Requirement: No contact with other companies
The interface SHALL load everything from its own server, and the browser SHALL be instructed to block anything else.

#### Scenario: Open every screen
- **WHEN** a member opens every screen of the app
- **THEN** the browser contacts only the household's own server

### Requirement: Logs without personal data
The server log SHALL NOT contain network addresses, names, user names, or secrets from links.

#### Scenario: Read the log after a day of use
- **WHEN** the person who runs the server reads its log
- **THEN** they find technical events only, and nothing that identifies a member or their device

### Requirement: What this server knows
The app SHALL have a page, open to everyone who can reach the server, that lists what the server can read, what it cannot read, and which optional features change that. A change that alters the list SHALL update this page in the same release.

#### Scenario: Read without an account
- **WHEN** anyone who can reach the server opens this page
- **THEN** they can read it without signing in

### Requirement: Encrypted backups
The person who runs the server SHALL be able to protect backup files with a passphrase.

#### Scenario: Stolen backup
- **GIVEN** a backup protected with a passphrase
- **WHEN** someone opens the file without it
- **THEN** they can read nothing in it
