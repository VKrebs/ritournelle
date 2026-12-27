# Spec Delta

## Purpose

Reminds each member of their chores with at most one notification a day, so that reminders stay useful and welcome.

## ADDED Requirements

### Requirement: One summary a day
The app SHALL send a member at most one notification per day, at a time they choose, 8:00 by default. It follows the member's own time zone.

#### Scenario: Several chores due
- **GIVEN** a member with three chores due today
- **WHEN** their chosen time comes
- **THEN** they receive one notification naming the chores in their language

#### Scenario: Several devices
- **GIVEN** a member with notifications on two devices
- **WHEN** the summary is sent
- **THEN** each device shows it once

### Requirement: Silence when there is nothing to do
The app SHALL NOT send a summary when the member has no due or overdue chore and no early notice.

#### Scenario: Free day
- **GIVEN** a member with nothing due today
- **WHEN** their chosen time comes
- **THEN** no notification is sent

### Requirement: Early notice of rare chores
The first summary in the 14 days before a chore that repeats monthly or less often SHALL announce it, even when nothing else is due. After that, it SHALL be mentioned only along with due chores.

#### Scenario: Boiler service in two weeks
- **GIVEN** a member with a yearly chore due in 14 days and nothing due today
- **WHEN** their chosen time comes
- **THEN** they receive one notification announcing it
- **AND** they receive none the next day if nothing is due

### Requirement: Only what concerns the member
A summary SHALL include chores assigned to, suggested to or claimed by that member, and no information about the balance.

#### Scenario: Chore claimed by someone else
- **GIVEN** a chore of Sam's that Nora claimed
- **WHEN** the summaries are sent
- **THEN** it appears in Nora's and not in Sam's

### Requirement: Member's choice
Notifications SHALL be off until a member turns them on. They SHALL be able to change the time, turn them off and send themselves a test.

#### Scenario: Turn on
- **WHEN** a member turns notifications on
- **THEN** the app explains, before the device asks for permission, that there is at most one a day, that this server will see on which days something is due, and that the notification travels encrypted through the maker of the browser

#### Scenario: Notifications left off
- **WHEN** someone reads the server's data
- **THEN** they find no summaries or sending times for a member who has not turned notifications on

#### Scenario: iPhone without installation
- **WHEN** a member turns notifications on in Safari on an iPhone without having installed the app
- **THEN** the app explains how to add it to the Home Screen first

### Requirement: Paused while away
A member who is away SHALL receive no summary.

#### Scenario: Back again
- **GIVEN** a member who was away for two weeks
- **WHEN** they are marked as back
- **THEN** the next summary covers the current day only

### Requirement: Late sending
If the server was unavailable at the chosen time, it SHALL send the summary when it returns within 3 hours, and otherwise not until the next day.

#### Scenario: Restart in the morning
- **GIVEN** a summary planned for 8:00 while the server is off
- **WHEN** the server returns at 9:00
- **THEN** the summary is sent once

### Requirement: Summaries the server cannot read
Summaries SHALL be prepared and encrypted on members' devices for the next 60 days, and decrypted on the device that receives them.

#### Scenario: Look at the server
- **WHEN** someone reads the server's data
- **THEN** they can see when a summary will be sent, and not what it says

#### Scenario: Chore done in the meantime
- **GIVEN** a chore that another member completed and synced before the sending time
- **WHEN** the summary is sent
- **THEN** it no longer mentions that chore

### Requirement: Discreet notifications
A member SHALL be able to have notifications show only the number of chores, without names.

#### Scenario: Phone on the table
- **GIVEN** a member who chose discreet notifications
- **WHEN** the summary arrives
- **THEN** the lock screen shows "2 chores today" and no names
