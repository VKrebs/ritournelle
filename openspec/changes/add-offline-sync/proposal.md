# Proposal

## Why

A server at home is often unreachable from outside, and phones lose their connection. The household chose full offline use: everything can be read and edited without a connection, and changes meet later.

## What Changes

- Every device keeps the household's data and works from it
- Changes made offline are queued and sent when the server is reachable
- The server puts encrypted changes in one order; every device applies the same rules to them
- Members can see what is waiting, and are told when a change was refused or replaced

## Capabilities

### New Capabilities
- `offline-sync`: working from local data, sending changes and settling conflicts

### Modified Capabilities

None.

## Impact

All later features change data only through this mechanism. This is the largest technical risk of the project, so it comes before the features that depend on it.
