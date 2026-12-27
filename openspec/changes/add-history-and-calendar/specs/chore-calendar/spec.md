# Spec Delta

## Purpose

Shows the household's chores across a month, so that members can see what was done, what is planned and where rare chores fall.

## ADDED Requirements

### Requirement: Month view
The calendar SHALL show one month with completed, due and expected chores on their days, and SHALL let members move between months and return to today.

#### Scenario: Weeks in the member's format
- **GIVEN** a member with the regional format of France
- **WHEN** they open the calendar
- **THEN** weeks start on Monday, and day and month names are in their language

#### Scenario: Overdue chore
- **GIVEN** a chore that was due three days ago
- **WHEN** a member opens the calendar
- **THEN** it appears on today, marked as late

### Requirement: Expected dates
Dates after a chore's next due date SHALL be shown as expected and SHALL look different from the confirmed next one, because they depend on when the chore is done.

#### Scenario: Weekly chore
- **GIVEN** a weekly chore next due on Friday
- **WHEN** a member looks at the following weeks
- **THEN** later Fridays are marked as expected, without a suggested member

### Requirement: Daily chores hidden by default
The month view SHALL leave out chores that repeat every day unless the member chooses to show them.

#### Scenario: Show daily chores
- **WHEN** a member turns on daily chores
- **THEN** they appear in the month, and the choice is remembered on that device

### Requirement: Day details
Selecting a day SHALL list everything done, due and expected on it, including daily chores. Due chores SHALL be loggable there with one tap.

#### Scenario: Complete from the calendar
- **WHEN** a member selects today in the calendar and taps a chore's control
- **THEN** it is logged exactly as from Today, with Undo and names

### Requirement: Month and day together
The calendar SHALL show the selected day's chores without scrolling: beside the month where the screen is wide enough, and directly below it otherwise. Selecting another day SHALL keep its first chores in view.

#### Scenario: Computer
- **GIVEN** a window 1240 pixels wide and 800 high
- **WHEN** a member opens the calendar on a day with six chores
- **THEN** all six are visible beside the month and can be completed without scrolling

#### Scenario: Phone
- **GIVEN** a screen 390 pixels wide and 760 high
- **WHEN** a member opens the calendar or selects any day
- **THEN** the whole month and at least the day's first two chores are visible above the navigation

### Requirement: Compact month
Where day cells are too narrow for names, the month SHALL show markers in place of names.

#### Scenario: Small screen
- **WHEN** a member opens the calendar on a 360-pixel-wide screen
- **THEN** all seven days fit without sideways scrolling, and each day's number of chores is available to screen readers
