# Spec Delta

## ADDED Requirements

### Requirement: Typed content is never translated
Text that people type SHALL be shown exactly as typed to every member, whatever their language.

#### Scenario: Chore named in French
- **GIVEN** a chore named "Arroser le ficus"
- **WHEN** a member using English opens the list
- **THEN** the name appears as "Arroser le ficus"
