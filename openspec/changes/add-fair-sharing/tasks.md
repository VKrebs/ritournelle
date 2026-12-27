# Tasks

## 1. Rules in the shared crate

- [ ] 1.1 Record shares and presence with the dates on which they changed; verify joining, leaving, absence and share changes
- [ ] 1.2 Add the balance calculation; verify every scenario and the worked example in the design
- [ ] 1.3 Add suggestions with their tie rules; verify that equal input gives equal results natively and in the browser
- [ ] 1.4 Add operations for shares, derive suggestions while replaying, and add both to the household export; verify by extending the randomised sync tests and the export test
- [ ] 1.5 Simulate a year for households of 2, 3 and 5 members with uneven chores; verify that members who follow suggestions stay between 85% and 115%, or record why not and adjust the rule

## 2. Screens

- [ ] 2.1 Add shares to Household; verify that displayed shares always total 100%, including three equal shares
- [ ] 2.2 Show the suggested member on each entry and in the chore form as "whoever is furthest behind"; verify in English and French, and that claiming a suggested chore works
- [ ] 2.3 Build the balance section of History with points, targets and the period; verify the wording in English and French, and the order of members
- [ ] 2.4 Add the percentages and the band to Today, joined to the line of rare chores; verify the first week, one absent member and eight members on a 360-pixel screen
