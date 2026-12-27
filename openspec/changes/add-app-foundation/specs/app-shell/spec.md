# Spec Delta

## Purpose

Defines how the app is installed on phones and computers, how people move around in it, and the quality every screen must meet.

## ADDED Requirements

### Requirement: Installable on devices
The app SHALL be installable from the browser on current versions of Android, iOS, Windows and macOS, under the name Ritournelle, and SHALL open without browser controls once installed.

#### Scenario: Install on iPhone
- **WHEN** a member opens the app in Safari on an iPhone without having installed it
- **THEN** the app shows how to add it to the Home Screen and can be dismissed

### Requirement: Main areas
The app SHALL offer Today, Calendar, History, Chores and Household from every main screen.

#### Scenario: Switch area
- **WHEN** a member selects another area
- **THEN** it opens in one tap and is marked as the current one

### Requirement: Accessible interface
Every screen SHALL meet WCAG 2.2 level AA. Primary touch targets SHALL measure at least 44 by 44 pixels.

#### Scenario: Keyboard and screen reader
- **WHEN** a member uses only a keyboard with a screen reader
- **THEN** they can complete every task the app offers

#### Scenario: Colour is not the only signal
- **WHEN** a screen uses colour to tell something, such as the current area
- **THEN** the same information is also given in text or shape

### Requirement: Blackboard and whiteboard
The app SHALL offer a dark display (blackboard) and a light one (whiteboard). It SHALL follow the device's setting until a member chooses one, and SHALL let them switch in one tap from every main screen.

#### Scenario: First visit on a dark device
- **WHEN** a member opens the app for the first time on a device in dark mode
- **THEN** it shows the blackboard

#### Scenario: Member's own choice
- **GIVEN** a member who switched to the whiteboard
- **WHEN** they reopen the app on that device, whatever its setting
- **THEN** it shows the whiteboard until they switch or choose "Same as device"

### Requirement: Fast start
Once visited, the app SHALL show its main screen within 2 seconds on a mid-range phone, whatever the connection.

#### Scenario: Slow network
- **GIVEN** a member who has opened the app before
- **WHEN** they open it on a very slow connection
- **THEN** the main screen appears within 2 seconds

### Requirement: Consistent typography
All screens SHALL use the same two typefaces and four text sizes. The handwritten typeface SHALL be used only for headings and members' names.

#### Scenario: Review of a new screen
- **WHEN** a screen is added or changed
- **THEN** the automated checks fail if it uses another typeface or text size
