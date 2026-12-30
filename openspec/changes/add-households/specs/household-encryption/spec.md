# Spec Delta

## Purpose

Makes household content readable only on the devices of its members, so that a stolen server, a copied backup or a curious operator reveals nothing about daily life at home.

## ADDED Requirements

### Requirement: Content encrypted on the device
Everything a household writes SHALL be encrypted on a member's device before it is sent: names, colours, settings, absences, and later shares, chores and completions. The server SHALL NOT receive the keys.

#### Scenario: Copy of the server's data
- **WHEN** someone obtains the complete data folder and log of the server
- **THEN** they cannot read any member's name or anything else the household wrote

#### Scenario: Copy kept for a later quantum computer
- **WHEN** someone keeps a copy of the server's data until a quantum computer can break today's key exchange
- **THEN** they still cannot read anything that the household wrote

### Requirement: What stays visible to the server
The server MAY know user names, which account belongs to which household, how many members a household has and which of them have a login, roles, public keys, sign-in methods, the names of signed-in devices, open invitations, the changes made to the list of members, and for every other change its time, its approximate size, and whether it concerns the household or which member. It SHALL NOT need anything else to work, except for features that say otherwise when turned on.

#### Scenario: New feature needs more
- **WHEN** a feature requires the server to read more
- **THEN** it is off by default, and turning it on first shows exactly what becomes readable and by whom

#### Scenario: Someone goes away
- **WHEN** a member marks themself as away
- **THEN** the server can tell that something about this member changed, but not what

### Requirement: Forbidden changes refused twice
The server SHALL refuse every change that its sender is not allowed to make, as far as what it can see tells. Every device SHALL check every change again, with the signature and the rights of its author, and SHALL ignore a change that is not allowed, whatever the server accepted.

#### Scenario: Member replaces the household's settings
- **GIVEN** a member who is not a manager and has modified their app
- **WHEN** it sends new settings for the household
- **THEN** the server refuses them

#### Scenario: Server that lets everything through
- **GIVEN** a server that has been tampered with and accepts these settings
- **WHEN** another member's device receives them
- **THEN** it ignores them

#### Scenario: Member invented by the server
- **WHEN** the server adds a member or a public key of its own to the household
- **THEN** no device accepts it, and none locks a key to it

#### Scenario: Member spoils the key
- **GIVEN** a member with a modified app who replaces the household key with one that nobody else can use
- **WHEN** a manager removes them
- **THEN** the household goes on with a new key, and everything written before the spoiled one is still readable

#### Scenario: Something cannot be read
- **WHEN** a device cannot read a part of what it is about to change
- **THEN** it says so and changes nothing, unless the person decides to replace it

### Requirement: Links carry the key
Invitation and reset links SHALL carry the means to unlock the household's content in the part of the address that browsers do not send to the server. Once a link is used, cancelled or expired, it SHALL open nothing that is written afterwards, not even together with an old copy of the server's data.

#### Scenario: Invitation opened
- **WHEN** an invited person opens the link and joins
- **THEN** they can read the household's content, and the server has not seen the secret in the link

### Requirement: Unlock a new device
After signing in on a new device, a member SHALL be able to unlock the content with their password, with a passkey that supports it, by approving the device from one they already use, or with their recovery code.

#### Scenario: Passkey that can unlock
- **GIVEN** a passkey that supports deriving a key
- **WHEN** a member signs in with it on a new device
- **THEN** the content opens without any further step

#### Scenario: Sign-in that cannot unlock
- **WHEN** a member signs in on a new device through the home login system
- **THEN** the app asks them to approve it from another device or to enter the recovery code

#### Scenario: Approval compared by eye
- **WHEN** a member approves a new device
- **THEN** both devices show the same short code, and the member confirms on each of them that they match
- **AND** a device on which nobody confirmed neither gives nor takes any key

#### Scenario: Server that keeps asking
- **GIVEN** a dishonest server that sends one approval request after another, to find one whose codes happen to match
- **WHEN** nobody taps on the member's devices
- **THEN** none of them answers, and each tap answers one request only
- **AND** after 3 answered requests in a row that were not completed, the device stops, warns that someone may be interfering, and points to the recovery code

#### Scenario: Request that the member did not make
- **WHEN** a device shows a request for approval
- **THEN** it says that approving gives the other device everything the member can read and do, and to approve only when holding that device
- **AND** what the server says about the other device, such as its name, is marked as unproven, and refusing is as easy as approving

### Requirement: Recovery code
The app SHALL give each member with a login a recovery code, and SHALL ask them to confirm that they stored it. They can replace it at any time. The server SHALL then delete what the old one opens.

#### Scenario: Someone else knows a password or a recovery code
- **GIVEN** a member who changes their password or recovery code because someone else may know the old one
- **WHEN** they say so
- **THEN** the app gives them new keys and the household a new key, so that an old copy of the server's data opens nothing written afterwards

#### Scenario: All devices lost
- **GIVEN** a member who lost their only device and kept the recovery code
- **WHEN** they sign in elsewhere and enter it
- **THEN** the content opens

#### Scenario: Household cannot be recovered
- **WHEN** the last member has neither a device, nor a password or passkey that unlocks, nor a recovery code
- **THEN** the content is lost for good; the app said so when it gave out the recovery code

### Requirement: Removal protects what follows
When a member is removed or signs out a lost device, everything written afterwards SHALL be encrypted with a new key that they do not receive.

#### Scenario: Former member keeps a copy
- **GIVEN** a removed member who kept their device
- **WHEN** the household writes something later
- **THEN** that device cannot read it, even with a copy of the server's data

### Requirement: Limits stated plainly
The page "What this server knows" SHALL state that the server delivers the app itself, and that a dishonest operator could therefore deliver a changed one.

#### Scenario: Reading the page
- **WHEN** a person reads the page
- **THEN** this limit is explained without technical terms
