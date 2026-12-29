# Spec Delta

## Purpose

Lets the household look back at what was done, by whom and when, for motivation, for transparency and to answer practical questions.

## ADDED Requirements

### Requirement: Timeline
The app SHALL show completions grouped by day, newest first, with the chore, the members and the points. All members see the same timeline.

#### Scenario: Look back a week
- **WHEN** a member opens the timeline
- **THEN** they see the last 7 days and can continue to earlier ones

#### Scenario: Retired chore
- **WHEN** the timeline includes a completion of a retired chore
- **THEN** it shows the chore's name and points as they were counted

### Requirement: Rule changes are visible
The timeline SHALL include changes to a chore's points, rhythm or assignment and to shares, with who made them, when, and the old and new values. Members SHALL be able to hide them.

#### Scenario: Points changed
- **WHEN** a manager changes a chore from 2 to 4 points
- **THEN** every member can see that change in the timeline

### Requirement: Balance over time
The app SHALL show the current balance of each member with its details, and each member's points per week for the last 8 weeks. These weeks SHALL start on the same day for the whole household, which a manager can change, so that everyone compares the same numbers.

#### Scenario: Compare weeks
- **WHEN** a member opens the balance section
- **THEN** they see 8 weeks with the points of each member, readable as text as well as graphically

#### Scenario: Members with different weeks
- **GIVEN** a household whose weeks start on Monday, and a member whose own weeks start on Sunday
- **WHEN** both this member and another one look at the points per week
- **THEN** they see the same numbers, for weeks that start on Monday
- **AND** the calendar of this member still starts on Sunday

### Requirement: Record per chore
The app SHALL show, for each chore, when it was last done and by whom, with the chores done longest ago first. Selecting a chore SHALL show all its completions.

#### Scenario: When was it last done?
- **GIVEN** the kettle was descaled by Sam 4 months ago
- **WHEN** a member opens the record per chore
- **THEN** it reads "4 months ago" and "Sam" in their language

### Requirement: No streaks or rankings
The history SHALL NOT show streaks, badges or a ranking of members.

#### Scenario: Missed day
- **GIVEN** a daily chore missed yesterday after 20 days
- **WHEN** a member opens the history
- **THEN** the day simply has no completion, and nothing refers to a broken run

### Requirement: Whole history offline
The complete history SHALL be available without a connection.

#### Scenario: Two years of history
- **GIVEN** a household with 5,000 completions
- **WHEN** a member opens the history offline on a mid-range phone
- **THEN** the first entries appear within 1 second
