# Spec Delta

## Purpose

Lets managers describe the household's chores, with the effort and rhythm of each, so that everyone works from the same agreed list.

## ADDED Requirements

### Requirement: Manage chores
A manager SHALL be able to create and edit chores. A chore SHALL have a name, effort points, a rhythm, a next due date, and a choice between counting from the day it was done (the default) and keeping fixed dates. Other members can see all of this but not change it.

#### Scenario: Create a yearly chore
- **WHEN** a manager creates "Boiler service", 5 points, every year, due 20 January
- **THEN** every member sees it with that due date

#### Scenario: Member without the manager role
- **WHEN** a member who is not a manager opens a chore
- **THEN** they see its details without any way to edit them

### Requirement: Effort points
Effort points SHALL be a whole number from 1 to 10. The app SHALL explain the scale with examples.

#### Scenario: Value outside the scale
- **WHEN** a manager enters 0 or 11 points
- **THEN** the chore is not saved and the allowed range is shown

### Requirement: Point changes do not rewrite the past
Changing a chore's points SHALL affect only completions logged after the change.

#### Scenario: Points raised
- **GIVEN** a chore completed ten times at 2 points
- **WHEN** a manager raises it to 3 points
- **THEN** the ten earlier completions still count 2 points each

### Requirement: Starter chores
The app SHALL offer ready-made chores with suggested points and rhythm in every supported language. Their names SHALL follow each member's language until a manager renames them.

#### Scenario: Starter chore in two languages
- **GIVEN** a manager added the starter chore "Clean the oven" without renaming it
- **WHEN** a member using French opens the list
- **THEN** they see "Nettoyer le four"

#### Scenario: Renamed starter chore
- **WHEN** a manager renames a starter chore
- **THEN** every member sees the new name exactly as typed

### Requirement: Retire a chore
A manager SHALL be able to retire a chore and restore it later. Its completions SHALL be kept.

#### Scenario: Retired chore
- **WHEN** a manager retires a chore
- **THEN** it is no longer due or suggested, and its past completions stay visible
