# Spec Delta

## Purpose

Shows how each member's contribution compares with the share the household agreed on, in a way that everyone can see and understand.

## ADDED Requirements

### Requirement: Adjustable fair shares
Every member SHALL have a fair share. Shares SHALL be equal by default, and a manager SHALL be able to change them. Displayed shares SHALL always add up to 100%.

#### Scenario: One member contributes less
- **WHEN** a manager sets the shares of three members to 40, 40 and 20
- **THEN** every member sees 40%, 40% and 20%

#### Scenario: New member with equal shares
- **GIVEN** two members with equal shares
- **WHEN** a third joins
- **THEN** each has one third from that day on

### Requirement: Balance against the fair share
The app SHALL show each present member's points as a percentage of their fair target, where 100% means exactly their fair share.

#### Scenario: Above and below
- **GIVEN** a member who earned 45 points against a target of 40
- **WHEN** anyone opens the balance
- **THEN** that member shows 113%, with 45 points and a target of 40

### Requirement: Period that counts
The balance SHALL count completions of the last 28 days, and of the last 84 days for chores that repeat monthly or less often. The app SHALL explain this next to the balance.

#### Scenario: Yearly chore two months ago
- **GIVEN** a member completed a yearly 5-point chore 60 days ago
- **WHEN** the balance is shown
- **THEN** those 5 points are included

#### Scenario: Weekly chore two months ago
- **GIVEN** a member completed a weekly chore 60 days ago
- **WHEN** the balance is shown
- **THEN** its points are not included

### Requirement: Absence is not a debt
Completions dated while a member was away or before they joined SHALL NOT increase their target.

#### Scenario: Back from holiday
- **GIVEN** a member at 100% who was away for two weeks
- **WHEN** they return
- **THEN** the work others did in those two weeks does not lower their balance

### Requirement: Leaving does not change the others
When a member leaves or deletes their account, the points and targets of the others for earlier completions SHALL stay the same.

#### Scenario: Member leaves
- **GIVEN** three members at 90%, 100% and 110%
- **WHEN** the first one leaves
- **THEN** the other two still show 100% and 110%

### Requirement: Share changes apply from then on
A change of shares SHALL apply only to completions dated on or after the day of the change.

#### Scenario: Share lowered
- **WHEN** a manager lowers a member's share today
- **THEN** the targets from completions before today stay the same

### Requirement: Balance on Today
Today SHALL show each present member's balance as a percentage, and everyone's effort over the past four weeks as one band made of a strand per member, thicker where they did more. Selecting the balance SHALL open its details.

#### Scenario: Open the details
- **WHEN** a member selects the balance on Today
- **THEN** the balance section of History opens, with each member's points, target and the period that counts

#### Scenario: Without sight or colour
- **WHEN** a member cannot see the band or tell its colours apart
- **THEN** the names and percentages next to it give the same balance as text

### Requirement: Neutral presentation
The app SHALL present the balance without ranking members, praising or blaming them, and SHALL NOT notify anyone about being behind.

#### Scenario: Member far behind
- **GIVEN** a member at 40% of their fair share
- **WHEN** the balance is shown
- **THEN** they are listed in the same order and style as everyone else

### Requirement: Too little history
The app SHALL show points without percentages until the household has 7 days of completions.

#### Scenario: First day
- **WHEN** a new household logs its first chore
- **THEN** the balance shows points and says that percentages follow after a week
