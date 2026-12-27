# Design

## Context

Completions carry the points they had when logged. Every device calculates by itself and all must agree. People will question the numbers, so each must be explainable in a sentence.

## Goals / Non-Goals

**Goals:**
- A balance that treats absence, new members and rare chores sensibly
- Identical results on every device

**Non-Goals:**
- Predicting who will be free or who likes which chore
- Rewards or rankings

## Decisions

### Two periods
Ordinary completions count for 28 days. Completions of chores that repeat monthly or less often count for 84 days. With one short period, a yearly chore would vanish from the balance within weeks; with one long period, the balance would react too slowly to daily effort.

### The target is built day by day
Each completion adds its points to the target of the members who were present on its date, in proportion to their shares on that date.

    earned(m) = sum of points credited to m in the period
    target(m) = sum over completions c in the period:
                points(c) × share(m, date(c)) / total share of members present on date(c)
    balance(m) = earned(m) / target(m)

A simpler rule (total points × today's share) would make someone returning from two weeks away look far behind, and would rewrite the past whenever shares change.

Example with 100 points, equal shares, and Sam away for the half in which 50 points were earned: Sam's target is 16.7, not 33.3.

### Suggestion
When a chore becomes open for its next date, suggest the present member with the lowest `(earned + open suggested points) / target`. Counting open suggestions spreads chores out instead of giving them all to one person. Ties go to the member with fewer open suggested points, then to the one who joined first.

### Suggestions are derived, not sent
A suggestion follows from the operations before it. Every device works it out while replaying them in order, so it never has to be stored or sent.

### A suggestion stays put
It is recalculated only when the suggested member goes away or leaves, or when the chore gets a fixed member. If it moved after every completion, people would see their chores change through the day.

### Rounding
Use exact fractions of points in calculations and round only for display.

## Risks / Trade-offs

- [The balance feels like being policed] → Neutral wording, no rankings or red for people, and no notification about being behind
- [Offline devices briefly suggest different members] → Suggestions are derived while replaying the numbered operations, so all devices agree after syncing
- [New households have too little data] → Show no percentage until the household has 7 days of history
