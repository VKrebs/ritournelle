# Spec Delta

## Purpose

Shows chores inside the calendar apps that members already use, so that rare chores can be planned alongside everything else.

## ADDED Requirements

### Requirement: Strictly opt-in
The calendar feed SHALL be off for every member until they turn it on themselves. The app SHALL NOT suggest it during setup or in messages, and nobody SHALL be able to turn it on for someone else.

#### Scenario: New member
- **WHEN** a member joins or the app is updated
- **THEN** no feed exists for them, and the server holds no readable chore

#### Scenario: Informed choice
- **WHEN** a member turns the feed on
- **THEN** the app first shows what becomes readable, for whom (this server and the calendar company), and asks for confirmation

### Requirement: Private feed per member
A member who turned the feed on SHALL get a private address that common calendar apps can subscribe to.

#### Scenario: Subscribe
- **GIVEN** a member who chose to show chore names
- **WHEN** they add the address to Google Calendar, Apple Calendar or Outlook
- **THEN** their chores appear as all-day events in the language they chose

### Requirement: Least possible content
The feed SHALL contain only the member's own chores. By default it SHALL show a number per day, such as "2 chores"; the member can choose to show names. Daily chores SHALL be left out unless the member includes them.

#### Scenario: Default content
- **WHEN** a member turns the feed on without changing anything
- **THEN** the calendar shows how many chores there are on a day, and no names

#### Scenario: Other members
- **GIVEN** a member with the feed turned on
- **WHEN** another member has chores due
- **THEN** these do not appear in the feed in any form

### Requirement: A year ahead
The feed SHALL contain due and expected dates for the next 12 months, and SHALL mark expected ones as such.

#### Scenario: Chore done early
- **GIVEN** a chore that counts from completion
- **WHEN** it is done a week early
- **THEN** the next time the calendar refreshes, its events have moved and none is duplicated

### Requirement: Replace or turn off
A member SHALL be able to replace their address or turn the feed off. The old address SHALL stop working at once, and turning it off SHALL delete the readable copy from the server.

#### Scenario: Feed turned off
- **WHEN** a member turns the feed off
- **THEN** the server holds no readable chore of theirs any more
- **AND** the app explains that the calendar company may keep what it already received

### Requirement: Clear expectations
Next to the feed, the app SHALL state that calendar apps can take up to a day to refresh and that online calendars need a server reachable from the internet.

#### Scenario: Server on a home network
- **GIVEN** a server with an address that only works at home
- **WHEN** a member turns the feed on
- **THEN** the app warns that online calendars cannot read it
