# Spec Delta

## ADDED Requirements

### Requirement: Nothing personal required
The app SHALL NOT ask for an email address, a phone number, a real name or a date of birth.

#### Scenario: Join with a nickname
- **WHEN** a person joins a household
- **THEN** a nickname is enough

### Requirement: Network addresses not kept
The server SHALL NOT use network addresses to slow down repeated sign-in failures, and SHALL NOT write them to its data or its log.

#### Scenario: After a failed sign-in
- **GIVEN** a failed sign-in
- **WHEN** someone examines the server's data folder and log
- **THEN** the network address it came from is in neither of them
