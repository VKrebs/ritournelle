# Spec Delta

## Purpose

Lets household members prove who they are in the way that suits them, and lets the household recover access without an email service.

## ADDED Requirements

### Requirement: Password sign-in
A member SHALL be able to sign in with a user name and a password of at least 16 characters. The app SHALL refuse commonly used passwords before anything is sent, and SHALL NOT send the password itself to the server.

#### Scenario: Wrong credentials
- **WHEN** someone enters a wrong user name or password
- **THEN** the message is the same in both cases and does not reveal whether the account exists

#### Scenario: Repeated failures
- **WHEN** ten sign-in attempts for an account fail within ten minutes
- **THEN** further attempts are delayed

### Requirement: Check against known leaks
The owner of the server SHALL be able to turn on a check of new passwords against a public list of leaked ones. It SHALL be off by default, since it contacts another service. A device SHALL ask that service directly, never through the server, and SHALL send only a part of a fingerprint that many passwords share.

#### Scenario: Leaked password
- **GIVEN** the check is turned on
- **WHEN** a member chooses a password that is known from a leak
- **THEN** the app refuses it and explains why

#### Scenario: Service does not answer
- **WHEN** the list cannot be reached
- **THEN** the member can still set their password, and the other rules apply

#### Scenario: Check left off
- **WHEN** the owner has not turned it on
- **THEN** no device contacts any service but the household's own server

### Requirement: Passkey sign-in
A member SHALL be able to add one or more passkeys and sign in with them.

#### Scenario: Sign in with a fingerprint
- **GIVEN** a member who added a passkey on their phone
- **WHEN** they confirm with their fingerprint
- **THEN** they are signed in without typing

### Requirement: Existing login system
The person who runs the server SHALL be able to connect one OpenID Connect provider and to turn off password sign-in.

#### Scenario: Unknown person from the provider
- **WHEN** someone signs in through the provider without an invitation or a linked account
- **THEN** no account is created and they are told to ask for an invitation

### Requirement: Always one way in
The app SHALL refuse to remove a member's last remaining sign-in method.

#### Scenario: Remove the only passkey
- **GIVEN** a member whose only sign-in method is one passkey
- **WHEN** they try to remove it
- **THEN** the app refuses and asks them to add another method first

### Requirement: Reset without email
A manager SHALL be able to create a reset link for a member of their household. The link SHALL work once and expire after 24 hours. When a manager is removed, the unused reset links that they created SHALL stop working.

#### Scenario: Member forgot their password
- **WHEN** the member opens the reset link from a manager
- **THEN** they choose a new sign-in method and all their other sessions end

#### Scenario: Only manager is locked out
- **WHEN** the person who runs the server uses the documented command on the server
- **THEN** it prints a reset link for that account, which restores sign-in
- **AND** the content opens with a recovery code or once another member approves

### Requirement: Session control
A member SHALL be able to see the devices where they are signed in and end any of those sessions.

#### Scenario: Lost phone
- **WHEN** a member ends the session of a lost phone
- **THEN** that phone can no longer reach the server, and removes its stored household data on its next contact

### Requirement: Protected first-run setup
A new server SHALL allow creating the first account only with a one-time setup code written to the server log. That account becomes the household's first manager.

#### Scenario: Correct setup code
- **WHEN** someone opens a new server and enters the setup code
- **THEN** they can create the first account and household, and the code stops working

#### Scenario: Missing setup code
- **WHEN** someone opens a new server without the code
- **THEN** they cannot create an account

### Requirement: No open registration
After setup, the server SHALL only allow new accounts through an invitation.

#### Scenario: Stranger finds the address
- **WHEN** a person without an invitation opens the server
- **THEN** they see the sign-in page and no way to register

### Requirement: Manage own sign-in methods
A member SHALL be able to add, replace and remove their passkeys and password, and link or unlink the existing login system. The app SHALL ask them to confirm who they are first when they last signed in more than 10 minutes ago.

#### Scenario: Change password
- **WHEN** a member replaces their password
- **THEN** the new one works at once, and all their other sessions end

#### Scenario: Phone left unlocked
- **GIVEN** a member who signed in yesterday
- **WHEN** someone uses their phone to add a passkey
- **THEN** the app first asks for one of the member's existing sign-in methods

### Requirement: Sign out
A member SHALL be able to sign out on the device they are using. The app SHALL then remove the household's data from it.

#### Scenario: Shared computer
- **WHEN** a member signs out
- **THEN** the sign-in page appears, and no household data can be read on that device any more

### Requirement: Delete own account
A member SHALL be able to delete their own account. Their login, sessions, name and colour SHALL be deleted, and what they did SHALL remain under "Former member". A last manager SHALL first name another one, unless they are the only member.

#### Scenario: Member leaves for good
- **WHEN** a member deletes their account
- **THEN** they can no longer sign in, and neither the server nor the other members' devices hold their name after syncing

#### Scenario: Only member of the household
- **WHEN** the only member of a household deletes their account
- **THEN** the app warns that the household will be deleted too, does so on confirmation, and the server is ready to be set up again
