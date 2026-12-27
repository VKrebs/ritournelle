# Design

## Context

Web notifications travel through services run by the browser makers. On iPhone and iPad they work only for apps added to the Home Screen. Calendar apps fetch feeds on their own schedule, from the internet.

## Goals / Non-Goals

**Goals:**
- A summary that is worth opening every time
- Honest expectations about what calendar feeds can do

**Non-Goals:**
- Writing into calendars directly through Google, Apple or Microsoft accounts
- Email

## Decisions

### Web Push with keys made by each server
The server creates its own keys on first start and stores them in the data folder. Nothing has to be registered with a publisher. Notification contents are encrypted between the server and the device.

### Devices prepare, the server sends
The server cannot read chores, so it cannot write a summary. Each time a device has synced, it calculates summaries for the next 60 days with `core`, only for members who turned notifications on, encrypts them with the household key, and stores them on the server with their sending times. Days without a summary have no entry, so nothing is sent. The server learns on which days, and at what time, such a member has something to do, and nothing more. For everyone else it learns nothing.

The member's device decrypts the summary when it arrives. If it cannot, it shows "You have chores today", because iPhones withdraw the permission from apps that receive a message and show nothing.
- *Alternative:* wake the device and let it calculate. Rejected: on free days it would have to show something.

If nobody opens the app for 60 days, reminders stop. The last summary says so.

### Late rather than missing, within limits
If the server was off at the chosen time, it sends the summary when it returns, up to 3 hours late. After that it waits for the next day.

### Calendar feed: strictly opt-in, and readable
Calendar companies must be able to read a feed, so it cannot be encrypted. It is the one feature that gives the server readable content. A member's own device writes the feed and sends it; no other device and no manager can. It contains only that member's chores, by default as a number without names.

Calendar apps cannot sign in, so the address contains a long random secret, and only a hash of it is stored. Events last all day and keep their identity when a date moves. The feed is updated when the member's app is open.

## Risks / Trade-offs

- [Calendar apps may take many hours to refresh] → Say so next to the feed, and use notifications for anything timely
- [Online calendars cannot reach a server on a home network only] → Detect local addresses and explain it
- [The secret address is shared by mistake] → Read-only, limited to one member's chores, and replaceable in one tap
- [Notifications stop silently when a phone withdraws permission] → Show the state per device in settings, remove expired devices and offer a test
- [A chore done on another device while everyone else is offline still appears in a summary] → The device checks its own data before showing it
- [Changing the server's keys disconnects all devices] → Include the keys in backups
