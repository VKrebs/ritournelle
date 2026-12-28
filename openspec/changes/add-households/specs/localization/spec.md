# Spec Delta

## ADDED Requirements

### Requirement: Language and format follow the member
A signed-in member's language and regional format, with its personal choices, SHALL apply on every device where they are signed in, and SHALL NOT affect other members. The choice between blackboard and whiteboard stays with each device.

#### Scenario: Two languages in one household
- **GIVEN** one member uses English and another uses French
- **WHEN** both open the same screen
- **THEN** each sees the interface in their own language

#### Scenario: Second device
- **GIVEN** a member who chose French with the format of Switzerland on their phone
- **WHEN** they sign in on a computer
- **THEN** the app uses French with the format of Switzerland there too
