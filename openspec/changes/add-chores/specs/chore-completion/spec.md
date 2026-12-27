# Spec Delta

## Purpose

Makes logging a finished chore effortless and correctable, because a log that takes effort will not be kept.

## ADDED Requirements

### Requirement: One-tap logging
A member SHALL be able to log a due chore as done with one tap from the opening screen, without a form or a confirmation. The result SHALL be visible within 100 milliseconds, with or without a connection.

#### Scenario: Log a chore
- **WHEN** a member taps the control of a due chore on Today
- **THEN** it is logged as done today by them, struck out, and the heading is updated

### Requirement: Immediate correction
After logging, the app SHALL offer Undo and the names of all present members, including those without a login, for at least 8 seconds after the last tap, without blocking other actions. Tapping a name SHALL add or remove that member at once, without a further step to save.

#### Scenario: Done together
- **GIVEN** Nora just logged a chore with one tap
- **WHEN** she taps Sam's name in the message
- **THEN** the chore is recorded as done by both, and each gets half the points

#### Scenario: Someone else did it
- **GIVEN** Nora just logged a chore that Sam did
- **WHEN** she taps Sam's name and then her own
- **THEN** the chore is recorded as done by Sam alone

#### Scenario: Last name
- **WHEN** a member taps the only selected name
- **THEN** it stays selected, because a completion always has at least one member

#### Scenario: Tapped by mistake
- **WHEN** the member chooses Undo
- **THEN** the completion is removed and the chore is due as before

### Requirement: Log with details
From a chore's details, a member SHALL be able to log it for one or more members and for today or a past date up to 30 days ago. Members and dates SHALL be chosen by tapping them, and the button that saves SHALL state in words what will be recorded.

#### Scenario: Two people, yesterday
- **WHEN** a member selects Nora and Sam and yesterday
- **THEN** the button reads "Done yesterday by Nora and Sam"
- **AND** using it records exactly that, and the next due date follows from yesterday

#### Scenario: Nobody selected
- **WHEN** no member is selected
- **THEN** the button cannot be used and asks to choose who did it

#### Scenario: Date in the future
- **WHEN** a member tries to choose a future date
- **THEN** the app does not allow it

### Requirement: Points go to whoever did it
Effort points SHALL go to the members who did the chore, whoever the chore belonged to. When several did it together, they SHALL receive equal parts.

#### Scenario: Done by someone else
- **GIVEN** a 3-point chore with Sam as its fixed member
- **WHEN** Nora logs it as done by herself
- **THEN** Nora receives 3 points and Sam none

#### Scenario: Done together
- **WHEN** a 3-point chore is logged for two members
- **THEN** each receives 1.5 points

### Requirement: Later correction
A member SHALL be able to change or remove a completion that they logged or that names them, wherever it is shown. A manager SHALL be able to do so for any completion. A chore's details SHALL show its latest completions. Tapping a name SHALL save at once.

#### Scenario: Forgot to add someone last week
- **WHEN** a manager opens last week's completion from the chore's details and taps Alex's name
- **THEN** the completion names Alex too, and the points are divided again

### Requirement: Same occurrence logged twice
When two members log the same occurrence before their devices have synced, the earlier completion SHALL count. The other member SHALL be told and offered to make it a shared completion.

#### Scenario: Two offline phones
- **GIVEN** two offline members both log the same chore due today
- **WHEN** both devices have synced
- **THEN** points are given once, and the later member can choose "We did it together"

### Requirement: Repeat on purpose
A member SHALL be able to log a chore again before it is next due, after being told that it was already done.

#### Scenario: Dishes twice in one day
- **GIVEN** the dishes were already logged today
- **WHEN** a member opens the chore and logs it again
- **THEN** the app shows who did it earlier, and on confirmation records a second completion with its points
