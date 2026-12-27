# Spec Delta

## Purpose

Decides who each chore belongs to, respecting preferences within the household while letting anyone step in.

## ADDED Requirements

### Requirement: Fixed member
A manager SHALL be able to give a chore a fixed member. A chore without one SHALL be open to everyone, which is the default.

#### Scenario: Agreed division
- **WHEN** a manager gives the bathroom to Nora
- **THEN** every occurrence is hers until a manager changes it

#### Scenario: Fixed member leaves
- **WHEN** the fixed member of a chore is removed from the household
- **THEN** the chore becomes open to everyone

### Requirement: Claim a chore
Any member SHALL be able to claim an open chore that belongs to someone else or to nobody. The claim SHALL apply to that occurrence only, and the claimer SHALL be able to release it.

#### Scenario: Take over once
- **GIVEN** a chore with Sam as its fixed member
- **WHEN** Nora claims it and completes it
- **THEN** Nora receives the points, and the next occurrence belongs to Sam again

#### Scenario: Two offline claims
- **GIVEN** two offline members claim the same chore
- **WHEN** both devices have synced
- **THEN** the earlier claim holds and the other member is told
