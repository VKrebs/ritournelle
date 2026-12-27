# Spec Delta

## Purpose

Answers "what needs doing?" at a glance when the app is opened, for the member and for the household, and keeps rare chores in view.

## ADDED Requirements

### Requirement: Today at a glance
The app SHALL open on Today. A sentence SHALL state how many chores are left for the member, followed by the member's own chores, then everyone else's grouped by member, then the rare chores ahead.

#### Scenario: Open the app
- **GIVEN** two chores due for the member and three for Sam
- **WHEN** the member opens the app
- **THEN** the heading says "Two chores for you today", and both groups are visible

#### Scenario: Nothing left
- **WHEN** a member has no chore left today
- **THEN** the heading says so, and what others have left stays visible

#### Scenario: Chore open to everyone
- **GIVEN** a due chore that belongs to nobody
- **WHEN** a member opens Today
- **THEN** it is listed in a group of its own for everyone

### Requirement: Rare chores ahead
Today SHALL always show the chores that repeat monthly or less often and fall due in the next 45 days, in order along a line that starts at today. Selecting one SHALL open its details.

#### Scenario: Yearly chore in three weeks
- **GIVEN** a yearly chore due in 21 days
- **WHEN** a member opens Today
- **THEN** it appears on the line with its date

#### Scenario: Too many to label
- **WHEN** names on the line would overlap
- **THEN** some chores show only a marker, and all of them remain available to touch, keyboard and screen readers

### Requirement: Clear chore entries
Each entry SHALL show the chore's name, the member it belongs to if there is one, its points and how late or how soon it is.

#### Scenario: Overdue chore
- **GIVEN** a chore that was due two days ago
- **WHEN** it is shown in the list
- **THEN** it is marked "2 days late" in words

### Requirement: Done chores stay visible
A chore completed today SHALL stay on Today until the end of the day, struck out, under the member who did it.

#### Scenario: Taking over a chore
- **GIVEN** a chore that belonged to Sam
- **WHEN** Nora completes it
- **THEN** it appears struck out among Nora's chores and no longer among Sam's

### Requirement: Larger households
When more than three other members are present, Today SHALL fold away those with nothing left to do today behind one line that states how many they are and can be opened.

#### Scenario: Six members
- **GIVEN** five other members, two of whom have nothing left today
- **WHEN** a member opens Today
- **THEN** three members are listed, followed by "2 others have nothing left today"

### Requirement: One member's chores
Selecting a member's name on Today SHALL list all their open chores, each leading to its details.

#### Scenario: Take one over
- **WHEN** a member selects Sam's name and then one of his chores
- **THEN** they can claim it for this time
