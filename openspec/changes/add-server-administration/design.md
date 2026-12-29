# Design

## Context

Storage names a household on every record since `add-households`, and the server cannot read what households write. Planned after version 1. See proposal.md for motivation.

## Goals / Non-Goals

**Goals:**
- Adding households without moving any data
- An owner who can tidy up, and still learns nothing about daily life elsewhere

**Non-Goals:**
- Public sign-up, billing or quotas
- Accounts that belong to several households

## Decisions

### Labels instead of household names
Names that people type are encrypted, so the server cannot show them to its owner. The owner writes a label when inviting a household. It is readable on the server, and the household can see it.
- *Alternative:* ask each household for a readable name. Rejected: it would give the server household content for a convenience of the owner.

### Counting accounts, not members
The overview counts accounts. The server also knows how many members have no login, but never their names, and the owner needs no list of them.

### Removal is a date, then a deletion
Removing sets a deletion date. Until then the server accepts sign-in and reading but refuses new operations, so a manager's device can still make the export. A daily job deletes what is due.

### What the server learns
The labels and the owner's account. No rule about household content changes, so `core` stays as it is. The page "What this server knows" names both.

## Risks / Trade-offs

- [The label itself says too much, such as a family name] → Suggest a neutral one, and show it to the household
- [An owner removes a household out of anger] → 14 days during which it can be restored by the owner and exported by its managers
