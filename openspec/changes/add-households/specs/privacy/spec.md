# Spec Delta

## ADDED Requirements

### Requirement: Nothing personal required
The app SHALL NOT ask for an email address, a phone number, a real name or a date of birth.

#### Scenario: Join with a nickname
- **WHEN** a person joins a household
- **THEN** a nickname is enough

### Requirement: Network addresses forgotten quickly
Network addresses used to slow down repeated sign-in failures SHALL be kept in memory only, for at most one hour.

#### Scenario: An hour after a failed sign-in
- **GIVEN** a failed sign-in more than one hour ago
- **WHEN** someone examines the server's memory, data folder and log
- **THEN** the network address it came from is in none of them
