# Spec Delta

## Purpose

Decides when each chore is due, so that rare chores come back at the right moment and a busy week does not create a pile of overdue items.

## ADDED Requirements

### Requirement: Rhythm
A chore SHALL repeat every 1 to 99 days, weeks, months or years.

#### Scenario: Every three months
- **GIVEN** a chore that repeats every 3 months
- **WHEN** a member opens it
- **THEN** its rhythm reads "Every 3 months" in their language

### Requirement: Counting from the day it was done
For a chore set to count from completion, the next due date SHALL be the completion date plus the rhythm.

#### Scenario: Done late
- **GIVEN** a chore every 3 months, due 1 March, that counts from completion
- **WHEN** it is done on 22 March
- **THEN** it is next due on 22 June

### Requirement: Keeping fixed dates
For a chore with fixed dates, the next due date SHALL be the first planned date after both the completion date and the date that was due.

#### Scenario: Done late on fixed dates
- **GIVEN** a chore every 3 months with fixed dates, due 1 March
- **WHEN** it is done on 22 March
- **THEN** it is next due on 1 June

#### Scenario: Done early on fixed dates
- **GIVEN** a yearly chore with fixed dates, due 20 January 2027
- **WHEN** it is done on 10 January 2027
- **THEN** it is next due on 20 January 2028

### Requirement: Short months
When a planned day does not exist in a month, the chore SHALL be due on that month's last day, and SHALL return to its planned day afterwards.

#### Scenario: Monthly on the 31st
- **GIVEN** a chore with fixed dates on the 31st of every month
- **WHEN** February comes
- **THEN** it is due on the last day of February, and then on 31 March

### Requirement: One overdue item
A chore SHALL appear at most once as overdue, however many dates were missed. Completing it once SHALL clear it.

#### Scenario: Daily chore missed three times
- **GIVEN** a daily chore missed for three days
- **WHEN** a member opens the list
- **THEN** it appears once, marked 3 days late

### Requirement: Due dates follow the log
When a completion is added, corrected or removed, the due date SHALL be recalculated from the remaining completions.

#### Scenario: Completion removed
- **GIVEN** a weekly chore done today by mistake
- **WHEN** the completion is removed
- **THEN** the chore is due again on its previous date

### Requirement: Rare chores
A chore SHALL count as repeating "monthly or less often" when its rhythm is in months or years, at least 4 weeks, or at least 28 days. The same definition SHALL apply everywhere in the app.

#### Scenario: Every four weeks
- **GIVEN** a chore that repeats every 4 weeks
- **WHEN** it is due within the next 45 days
- **THEN** it appears among the rare chores on Today, like a monthly chore

### Requirement: Days of the household
Due dates and completion dates SHALL be calendar days in the household's time zone, wherever a member is.

#### Scenario: Member abroad
- **GIVEN** a household in Paris and a member travelling in Montreal
- **WHEN** it is 1 January in Paris and still 31 December in Montreal
- **THEN** both members see the chores due on 1 January
