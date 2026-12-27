# Proposal

## Why

Self-hosters need an app they can install and keep running with little effort, and every later change needs a place for data, text and screens. Localization is included from the first screen because adding it afterwards means revisiting every one.

## What Changes

- A single server program that serves the interface, stores data and can be run with Docker
- An installable web app with five areas: Today, Calendar, History, Chores, Household
- One visual style, as a blackboard or a whiteboard
- English and French interface, with regional dates, numbers and first day of the week

## Capabilities

### New Capabilities
- `self-hosting`: installing, configuring, upgrading and backing up a server
- `localization`: interface languages, regional formats and translation rules
- `privacy`: what the server and other companies can learn, and saying so
- `app-shell`: installation on devices, navigation, accessibility and responsiveness

### Modified Capabilities

None.

## Impact

Creates the repository structure, the build, the Docker image and the continuous checks. Introduces the shared Rust crate that later changes extend.
