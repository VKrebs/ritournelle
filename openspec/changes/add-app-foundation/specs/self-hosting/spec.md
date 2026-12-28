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

### Requirement: Safety copies under the owner's control
The server SHALL keep the copies it makes before an upgrade or a restore until the owner deletes them. It SHALL provide commands that list these copies and delete one, also in the container and while the server runs. These commands SHALL NOT touch the data in use.

#### Scenario: See what is kept
- **GIVEN** an upgrade and a restore that each left a copy
- **WHEN** the owner lists the copies
- **THEN** they see the name, date and size of both, and that a passphrase does not protect them

#### Scenario: Delete a copy
- **WHEN** the owner deletes one copy by its name while the server runs
- **THEN** that copy is gone, and the other copies and the data in use are unchanged

#### Scenario: Wrong name
- **WHEN** the owner asks to delete the database in use, or a file outside the data folder
- **THEN** nothing is deleted, and the message says which names can be deleted

### Requirement: Messages that fit the installation
Messages of the program that tell the owner to run a command SHALL name the command that works in their installation, with or without Docker Compose.

#### Scenario: After a restore in Docker Compose
- **GIVEN** a server installed with the documented Docker Compose example
- **WHEN** a restore has finished
- **THEN** the message names the `docker compose` command that starts the server, and says how to get at the copy of the old data

### Requirement: Restricted containers
In the documented Docker Compose example, every container SHALL run with a read-only file system except for its data, without any system right that it does not need, without a way to gain more, and with a limit on memory and processes.

#### Scenario: Someone takes over a container
- **GIVEN** the documented installation
- **WHEN** a program inside one of the containers tries to change files outside its data folder, or to use a system right that the container does not need
- **THEN** the system refuses it

### Requirement: Known weaknesses are found
The project SHALL check its libraries and images for published security weaknesses on every change and at least once a week, and SHALL refuse a change that adds a serious one with a known fix.

#### Scenario: A weakness is published
- **GIVEN** a library in use
- **WHEN** a serious weakness in it is published
- **THEN** the maintainers are told within a week, without any change to the project

### Requirement: Verifiable images
Published images SHALL be signed and carry a list of what they contain, and SHALL be built from base images fixed by their exact content.

#### Scenario: Check an image before using it
- **WHEN** an owner follows the guide to check a published image
- **THEN** they can tell that the project built it from a named version of the source, and see which libraries it holds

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

### Requirement: Licences of the parts
The app SHALL give the licence texts of every library and typeface it contains to everyone who can use it, and every published image SHALL contain them.

#### Scenario: Read the licences
- **WHEN** someone follows the link to the licences in the About section
- **THEN** they see each part with its version and the full text of its licence

#### Scenario: A part without a licence text
- **WHEN** a contribution adds a library whose licence text cannot be found
- **THEN** the automated checks fail and name the library
