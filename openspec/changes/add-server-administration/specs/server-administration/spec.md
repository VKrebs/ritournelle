# Spec Delta

## Purpose

Lets the person who runs the server decide which households may use it, without giving them a view into the private life of those households.

## ADDED Requirements

### Requirement: Server owner
The account that set up the server SHALL be the server owner. The owner SHALL be able to pass this on to another account, and a server SHALL always have exactly one.

#### Scenario: Owner wants to leave
- **WHEN** the server owner tries to delete their account
- **THEN** the app asks them to pass the ownership on first

### Requirement: Invite households
The server owner SHALL be able to create an invitation for a new household, with a label of their own, which works once and expires after 7 days. The person who accepts it SHALL become that household's first manager.

#### Scenario: Grandparents join
- **GIVEN** an invitation that the owner labelled "Grandparents"
- **WHEN** a person accepts it
- **THEN** they manage the new household, see the label the owner gave it, and see nothing of the other households

### Requirement: Overview of households
The server owner SHALL see each household's label, number of accounts and date of last use. Everything else about it stays encrypted, as `household-encryption` requires.

#### Scenario: Look at another household
- **WHEN** the owner opens the server section
- **THEN** other households show only their label, number of accounts and date of last use

### Requirement: Remove a household
The server owner SHALL be able to remove a household. The app SHALL first require typing its label, and its data SHALL be deleted after 14 days, during which the owner can restore it.

#### Scenario: Removed by mistake
- **GIVEN** a household removed 3 days ago
- **WHEN** the owner restores it
- **THEN** its members can sign in and find everything as before

#### Scenario: Export before the end
- **GIVEN** a household that was removed
- **WHEN** one of its managers signs in during the 14 days
- **THEN** they can still download its data, and can do nothing else
