# Design

## Context

All data is already on each device after `add-offline-sync`. The calendar feed in `add-reminders` needs the same expected dates as the calendar.

## Goals / Non-Goals

**Goals:**
- One calculation of expected dates for the calendar and the feed
- Smooth use with years of history

**Non-Goals:**
- Moving chores by dragging them in the calendar
- Week and year views
- A separate export of the history; the household export from `add-households` contains it

## Decisions

### Expected dates come from the shared crate
`core` gets one function that returns due and expected dates for a period. For chores counting from completion it assumes each one is done on its due date, and an overdue one today.

### Rule changes come from the sync log
The operations already hold author, time and new values. The timeline reads them, so no second audit log is needed. The previous value follows from the operations before, while the device replays them.

### Own month grid
A plain table-like grid with seven columns is small, and gives full control of accessibility and regional formats.
- *Alternative:* a calendar library. Rejected: most are built around timed events, which this app does not have.

### Loading in parts
The timeline loads 7 days at a time from local storage, using an index by date.

## Risks / Trade-offs

- [Expected dates look like promises] → Different appearance, a text explanation, and no suggested member
- [A full month is hard to read on a phone] → Markers in the grid and names in the day details
