# Spec Delta

## Purpose

Defines who belongs to a household, who may change its rules and how people join, pause and leave.

## ADDED Requirements

### Requirement: Household isolation
A member SHALL only be able to see and change data of their own household. Version 1 SHALL hold one household per server, and SHALL store and check data as if there could be several.

#### Scenario: Guess another household's data
- **GIVEN** a test server with two households
- **WHEN** a member of one requests data of the other
- **THEN** the server answers as if it did not exist

### Requirement: Members and managers
Every person in a household SHALL be a member, and one or more members SHALL be managers. There is no other distinction between members.

#### Scenario: Member tries to change household rules
- **WHEN** a member who is not a manager tries to change a role, invite someone or remove a member
- **THEN** the change is refused with an explanation

#### Scenario: Last manager
- **WHEN** someone tries to remove the last manager or take away their role
- **THEN** the app refuses and asks to name another manager first

### Requirement: Invitations
A manager SHALL be able to create an invitation link for their household that works once and expires after 7 days. Before joining, the person SHALL see who invited them and what members can see about each other.

#### Scenario: Join a household
- **WHEN** a person opens a valid invitation and creates an account
- **THEN** they become a member of that household

#### Scenario: Expired invitation
- **WHEN** a person opens a used or expired invitation
- **THEN** they are told to ask for a new one

### Requirement: Member without a login
A manager SHALL be able to add a member by name only. An invitation SHALL be able to link an account to them later.

#### Scenario: Link an account later
- **GIVEN** a member added by name
- **WHEN** they accept an invitation created for them
- **THEN** they keep their name, their colour and everything recorded under them

### Requirement: Temporary absence
A member SHALL be able to mark themselves away and back again. A manager SHALL be able to do so for anyone in the household.

#### Scenario: Going on holiday
- **WHEN** a member is marked away
- **THEN** every member sees that they are away, until they or a manager mark them as back

### Requirement: Leaving a household
A manager SHALL be able to remove a member. What they did SHALL remain, under the member's name or anonymously, as the manager chooses. Open invitations that the removed member created SHALL stop working, and so SHALL those of a manager who loses the role.

#### Scenario: Remove and anonymise
- **WHEN** a manager removes a member and chooses to anonymise
- **THEN** the app shows "Former member" wherever they appeared, and their name and account are deleted from the server

#### Scenario: Removed manager kept a link
- **GIVEN** a manager who created an invitation and kept its link
- **WHEN** another manager removes them
- **THEN** the link no longer works

### Requirement: Household name
A household SHALL have a name, which its first manager chooses and a manager can change. The server SHALL NOT be able to read it.

#### Scenario: Invited to a household
- **WHEN** a person opens an invitation
- **THEN** they see the name of the household that they are about to join

### Requirement: Household time zone
A household SHALL have one time zone, which decides when a day starts for the whole household. A manager SHALL be able to change it.

#### Scenario: Member abroad
- **GIVEN** a household in Paris and a member travelling in Montreal
- **WHEN** it is 1 January in Paris and still 31 December in Montreal
- **THEN** the household's date is 1 January for both members

### Requirement: Own profile
A member SHALL have a name and a colour, and SHALL be able to change their own. Two present members SHALL NOT share a colour while an unused one is left. A manager SHALL be able to change the name and colour of a member without a login.

#### Scenario: Choose a colour when joining
- **GIVEN** a household where yellow and pink are taken
- **WHEN** a person joins through an invitation
- **THEN** they choose among the remaining colours

#### Scenario: Rename
- **WHEN** a member changes their name
- **THEN** the new name appears everywhere, also for what they did before

#### Scenario: Name of someone without a login
- **GIVEN** a member added by name, with a spelling mistake
- **WHEN** a manager corrects it
- **THEN** the corrected name appears everywhere

### Requirement: Manage roles
A manager SHALL be able to make any member with a login a manager, and to take that role away.

#### Scenario: Second manager
- **WHEN** a manager gives the role to Sam
- **THEN** Sam can invite and remove members at once

### Requirement: Open invitations
A manager SHALL be able to see their household's unused invitations with their expiry dates and to cancel them.

#### Scenario: Link sent to the wrong person
- **WHEN** a manager cancels an invitation
- **THEN** its link stops working at once

### Requirement: Household export
A manager SHALL be able to download all data of their household as one readable file in an open, documented format. The file SHALL be made on their device, with a warning that it is not encrypted.

#### Scenario: Move elsewhere
- **WHEN** a manager downloads the household's data
- **THEN** the file contains everything the household wrote, and no passwords or keys
