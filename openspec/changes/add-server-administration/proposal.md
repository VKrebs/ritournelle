# Proposal

## Why

Version 1 serves one household per server. People who host the app will want to offer it to relatives or friends without running a second server, and a public service needs the same separation. This change is planned for after version 1.

## What Changes

- A server can hold several households, each invited by the server owner
- A Server area where the owner sees only their own label for each household, its number of accounts and its last use
- Removing a household, with 14 days to restore it

## Capabilities

### New Capabilities
- `server-administration`: the server owner, households on the server, and their removal

### Modified Capabilities

None.

## Impact

Storage already keeps every household apart (`household-membership`), so this change adds screens and rules rather than moving data.
