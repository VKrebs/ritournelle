# Proposal

## Why

Rare chores get forgotten because nobody holds them in mind, and daily ones are only logged if logging takes no effort. This change delivers the core of the app: what needs doing, when, and one tap to say it is done.

## What Changes

- Managers create chores with effort points and a rhythm, starting from ready-made examples if they wish
- Each chore counts from the day it was done or keeps fixed calendar dates
- A chore can belong to a fixed member, and anyone can claim it
- The Today screen shows what is due, what is late and which rare chores are ahead
- One tap logs a completion, with undo and correction afterwards

## Capabilities

### New Capabilities
- `chore-catalog`: creating, editing and retiring chores
- `chore-scheduling`: when a chore is due, overdue and due again
- `chore-assignment`: fixed members and claiming
- `chore-completion`: logging, correcting and sharing completions
- `chore-list`: the Today list

### Modified Capabilities
- `localization`: what people type is never translated

## Impact

Extends the shared crate with due dates and completions, and the sync operations from `add-offline-sync` with chores and completions.
