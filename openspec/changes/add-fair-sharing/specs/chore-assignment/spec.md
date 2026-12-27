# Spec Delta

## ADDED Requirements

### Requirement: Fair suggestion
For a chore without a fixed member, the app SHALL suggest the present member who is furthest below their fair share, counting the chores already suggested to them. Today SHALL list it among that member's chores, marked as suggested.

#### Scenario: Several chores open at once
- **GIVEN** one member is slightly behind and three chores open on the same day
- **WHEN** suggestions are made
- **THEN** they are spread once that member would no longer be the furthest behind

#### Scenario: Suggested, not imposed
- **GIVEN** a chore suggested to Alex
- **WHEN** Nora opens Today
- **THEN** it reads "suggested for Alex", and Nora can claim it or log it as her own

### Requirement: Stable suggestion
A suggestion SHALL stay with the same member until the chore is done, unless that member goes away or leaves, or a manager gives the chore a fixed member.

#### Scenario: Others complete chores meanwhile
- **GIVEN** a chore suggested to Alex this morning
- **WHEN** other members complete chores during the day
- **THEN** it is still suggested to Alex

### Requirement: Cover for absence
While a chore's fixed member is away, the app SHALL suggest it to someone present, and SHALL return it to the fixed member afterwards.

#### Scenario: Fixed member on holiday
- **GIVEN** the recycling belongs to Sam, who is away
- **WHEN** it falls due
- **THEN** it is suggested to a present member

#### Scenario: Everyone is away
- **WHEN** all members are away
- **THEN** chores are shown without a member

### Requirement: Preferences balance out
Points earned from chores with a fixed member SHALL count in the balance like any others, so that suggestions make up for them.

#### Scenario: Someone dislikes a chore
- **GIVEN** Sam dislikes cleaning the bathroom, and it has Nora as its fixed member
- **WHEN** Nora's points for it raise her balance above Sam's
- **THEN** other chores are suggested to Sam before Nora
