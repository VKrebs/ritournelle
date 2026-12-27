# Proposal

## Why

Chores that come round every few months are forgotten without a reminder, but too many notifications would make the household stop using the app. One useful summary a day, and chores in the calendars people already use, meet both needs.

## What Changes

- One daily phone notification at a time each member chooses, and none when there is nothing to say
- Early notice of rare chores in that same summary
- A private calendar feed for each member

## Capabilities

### New Capabilities
- `daily-summary`: the single daily notification
- `calendar-feed`: chores in external calendar apps

### Modified Capabilities

None.

## Impact

Adds a timed job to the server and outgoing connections to the notification services of browser makers, only once a member turns notifications on.
