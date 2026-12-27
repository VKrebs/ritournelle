# Spec Delta

## Purpose

Lets every member read and edit household data without a connection, and guarantees that all devices end up agreeing once they reach the server.

## ADDED Requirements

### Requirement: Full use without a connection
After a first successful visit, a member SHALL be able to open the app, read all household data and make every change their role permits without a connection. Signing in, invitations and sign-in methods need the server.

#### Scenario: Manager edits offline
- **GIVEN** a manager whose phone has no connection
- **WHEN** they change household data
- **THEN** the change shows at once and is kept until it can be sent

#### Scenario: App closed before sending
- **GIVEN** changes that are waiting to be sent
- **WHEN** the member closes the app and opens it the next day
- **THEN** the changes are still there and are sent when the server is reachable

### Requirement: Automatic sending
The app SHALL send waiting changes and fetch new ones without being asked whenever it is open and the server is reachable.

#### Scenario: Connection returns
- **WHEN** the connection returns while the app is open
- **THEN** waiting changes are sent within 10 seconds

#### Scenario: Two open devices
- **GIVEN** two connected members with the app open
- **WHEN** one makes a change
- **THEN** the other sees it within 5 seconds

### Requirement: Visible sync state
The app SHALL show when it is offline and which changes are waiting, without blocking the member.

#### Scenario: Waiting changes
- **WHEN** a member makes two changes offline
- **THEN** both are marked as waiting until the server confirms them

### Requirement: Rules checked by every device
The server SHALL give every change its place in one order without being able to read it. Every device SHALL check each change against its author's permissions at that place, and SHALL ignore those that are not allowed.

#### Scenario: Role removed while offline
- **GIVEN** a manager edits data offline
- **AND** another manager takes away their role in the meantime
- **WHEN** the edit reaches the server
- **THEN** every device ignores it, and the author is told why

#### Scenario: Modified app
- **WHEN** a member uses a modified app to take the manager role without being given it
- **THEN** the other members' devices show no change

### Requirement: Tampering is noticed
The app SHALL warn members when the server hides, reorders, alters or removes changes that a device has already seen.

#### Scenario: Server restored from an old backup
- **GIVEN** the server was restored from last week's backup
- **WHEN** a member's device connects
- **THEN** the app says that recent changes are missing on the server and offers to send them again from this device

### Requirement: Separate details are both kept
When two managers change different details of the same item, the app SHALL keep both changes.

#### Scenario: Name and points
- **GIVEN** two managers are offline
- **WHEN** one renames an item, the other changes another detail of it, and both reconnect
- **THEN** the item has both changes

### Requirement: Later edit wins
When two managers change the same detail, the edit that was made later SHALL win, even if it arrives first. The manager whose edit was replaced SHALL be told.

#### Scenario: Late arrival of an older edit
- **GIVEN** one manager edits a detail offline on Monday
- **AND** another edits the same detail on Wednesday
- **WHEN** the first manager reconnects on Thursday
- **THEN** Wednesday's value stays and the first manager is told

### Requirement: Nothing counted twice
Sending the same change more than once SHALL have the same effect as sending it once.

#### Scenario: Connection drops during sending
- **WHEN** the connection fails after the server accepted a change but before the device knew
- **THEN** the device sends it again and the data contains it once

### Requirement: Devices agree
Devices that have received the same changes SHALL show the same data and the same calculated results.

#### Scenario: Different order of arrival
- **WHEN** three devices make changes offline and reconnect in any order
- **THEN** all three show identical data after syncing

### Requirement: Update without loss
A new version of the app or server SHALL NOT cause waiting changes to be lost.

#### Scenario: Server upgraded while a phone was offline
- **GIVEN** a phone with waiting changes from the previous version
- **WHEN** it reconnects after the server was upgraded
- **THEN** its changes are applied, or the app updates itself first and then sends them

### Requirement: Signing out with waiting changes
When a member signs out while changes are waiting to be sent, the app SHALL say how many would be lost and offer to stay signed in.

#### Scenario: Sign out offline
- **GIVEN** two waiting changes and no connection
- **WHEN** the member signs out
- **THEN** the app warns that two changes would be lost, and signs out only on confirmation
