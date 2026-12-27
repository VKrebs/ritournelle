# Spec Delta

## Purpose

Lets a person with modest technical skills install the app on their own server or NAS, keep it up to date and recover it from a backup.

## ADDED Requirements

### Requirement: Single container installation
The server SHALL run from one container image with one persistent data folder and no other required service. Images SHALL be available for 64-bit Intel/AMD and 64-bit ARM.

#### Scenario: Fresh installation
- **GIVEN** a machine with Docker and the documented example configuration
- **WHEN** the owner starts the container
- **THEN** the app answers on the configured address without any database setup

### Requirement: Automatic data upgrades
The server SHALL upgrade its stored data when a newer version starts, and SHALL save a copy of the data first.

#### Scenario: Upgrade succeeds
- **WHEN** a newer image starts with existing data
- **THEN** everything stored before is available unchanged

#### Scenario: Upgrade fails
- **WHEN** the data upgrade cannot finish
- **THEN** the server stops with a clear message and the saved copy is intact

### Requirement: Backup and restore
The server SHALL provide a documented command that creates a consistent backup file while running, and one that restores it.

#### Scenario: Restore on another machine
- **GIVEN** a backup file from one server
- **WHEN** the owner restores it on a new installation
- **THEN** it holds the same data as the first server

### Requirement: Insecure setup warning
The app SHALL show a warning when it is reached without HTTPS, naming the features that will not work.

#### Scenario: Plain HTTP
- **WHEN** someone opens the app over HTTP on an address other than localhost
- **THEN** a message says that passkeys, notifications and offline use need HTTPS

### Requirement: No telemetry
The server SHALL NOT send usage data anywhere. Its outgoing connections are limited to features that the owner or members turn on.

#### Scenario: Default installation
- **GIVEN** a server with no login system configured and no member using notifications
- **WHEN** it runs normally
- **THEN** it makes no outgoing connections

### Requirement: Source code offer
The app SHALL show its version, its license and a link to the matching source code to everyone who can use it.

#### Scenario: Member looks for the source
- **WHEN** a member opens the About section
- **THEN** they see the version, AGPL-3.0 and a source link that can be changed in the server settings
