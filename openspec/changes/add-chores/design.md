# Design

## Context

Devices log completions offline and may send them late or in a different order. Due dates must come out the same everywhere. See `add-offline-sync` for how changes travel.

## Goals / Non-Goals

**Goals:**
- Corrections to the past always lead to the right due date
- Logging never waits for anything

**Non-Goals:**
- Skipping or postponing an occurrence
- Times of day for chores

## Decisions

### Due dates are derived
`core` calculates the current due date from the chore's rhythm, its first due date and its completions. Nothing stores "next due" as the truth, so undoing, correcting and late arrivals need no special handling.
- *Alternative:* store the next due date and update it. Rejected: every correction would need its own repair logic.

When a manager sets a new due date or rhythm, that edit becomes the new starting point. Earlier completions stay in the history and no longer influence due dates.

### An occurrence is the chore plus its due date
Each completion records the occurrence it answers. Two completions of the same occurrence are therefore recognised as duplicates. A deliberate repeat is marked as such and is never treated as a duplicate.

### Fixed dates count from the first date
Planned dates are first date + n × rhythm, never previous date + rhythm. Otherwise a chore on the 31st would move to the 28th after February and stay there.

### Completions keep their own points
The points are copied from the chore when it is logged. An offline completion uses the points known on that device.

### Dates, not moments
Due dates and completion dates are calendar dates in the household's time zone. The exact time is kept only to order two completions.

## Risks / Trade-offs

- [One tap makes mistakes easy] → Undo and tappable names right after, and corrections later in the history
- [Long histories slow the calculation] → Calculate from the last completion of each chore and test with 5,000 completions
