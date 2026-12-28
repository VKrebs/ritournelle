# Localization Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** People choose the language of the app and, separately, the country whose dates, times, numbers and weeks they are used to. Each of these four can then be changed on its own. The header shows today's date, and a new language is one contributed file.

**Architecture:** One pure module turns a language and a country into formats, and everything that shows a date or a number goes through it, texts included. The choice of both is kept on the device, like the display, and changes the page at once. A lengthened test language, made only by the browser tests, shows where longer texts break and where a text escaped translation.

**Tech Stack:** Nothing new. `Intl` of the browser, `intl-messageformat` 13, React 19, Playwright 1.66.

**Spec:** `openspec/changes/add-app-foundation/`: `specs/localization/spec.md`, "What this server knows" in `specs/privacy/spec.md`, and group 4 of `tasks.md`.

## Global Constraints

- Every text ships in English and French in the same task. No visible text in program code.
- Values of the look only in `tokens.css`; a component's style only in its own module; "start" and "end", never "left" and "right".
- Every screen meets WCAG 2.2 AA. Main touch targets measure at least 44 by 44 pixels.
- Nothing outside `web/src/formats.ts` calls `Intl` for a date, a time or a number that people read.
- Nothing kept on the device is needed to run the app.
- The time zone is the one of the device. A household's own time zone comes with `add-households`.
- Commits and pull request titles follow Conventional Commits, one line only: no body, no footer, no co-author line.

## Review Focus

1. A tab left open while the server was upgraded: the file of the other language is gone. Choosing it still leads to the app in that language. (Task 2)
2. The page stays open past midnight, or a phone brings it back the next morning: the date in the header is right. (Task 4)
3. A browser set to a language or a country that the app does not know, such as Japanese: everything is readable, with one consistent way of writing dates and numbers. (Task 1)
4. The language is changed while a notice is open, on any screen: nothing stays behind in the earlier language, the tab's title and what a screen reader says included. (Task 2)
5. The browser refuses storage: both choices work until the page closes. (Task 2)

## Decisions to review

| Decision | Why | Instead of |
|---|---|---|
| A country sets dates, times, numbers and weeks at once; each can then be changed on its own | Quick for most, and nobody is held to the habits of a country. Decided by the owner | The country alone, or four settings from the start |
| A personal choice stays when another country is chosen | It was made on purpose; "Spain: Monday" gives it back to the country | Starting over |
| The personal choices are shown as examples: "28/12/2026", "2:30 PM" | They say what one gets, and need no translation | Names such as "Day first" |
| Our own small rule for "English words, French formats" | Tried: browsers do it well for English, but French with the United States gave French numbers and dates | Trusting the browser |
| A written-out date keeps the natural order of the language when that language never uses the country's order: "lundi 28 décembre" also with the United States. Digits do follow: 12/28/2026 | "lundi décembre 28" is not French | Forcing the order |
| About 35 countries, in a small data file: Europe, North America, Australia, New Zealand, Brazil, Mexico | The languages planned; a line adds another | All 250 |
| Languages as three buttons, countries as the browser's own list | Few and many | The same control for both |
| "Same as device" stays the default for both | Most people never need to choose | Asking at the first visit |
| The names of languages and countries come from the browser | Nothing to translate, and a new language names itself | A text in each file |
| The lengthened language exists only in the tests | Nobody can choose it by mistake, and it costs no download | A hidden language in the app |
| The date in the header has no year | It says which day it is, as in the prototype | "Monday 28 December 2026" |

## Files

| File | Responsibility |
|---|---|
| `web/src/regions.json` | Countries, with their languages and the first day of the week |
| `web/src/formats.ts` | Dates, times, numbers and weeks for a language and a country |
| `web/src/format.ts` | Texts; its counts, numbers and dates go through `formats.ts` |
| `web/src/language.ts`, `web/src/region.ts` | What is chosen, and changing it |
| `web/src/screens/Formats.tsx` | Country, example and personal choices, a part of Household |
| `web/src/parts/{Choices,Select}.tsx` with their modules | A group of buttons to choose one from; a labelled list |
| `web/src/shell/Today.tsx` | The date in the header |
| `web/e2e/longer.ts`, `web/e2e/longer.spec.ts` | The lengthened language and what it checks |

---

### Task 1: Formats of a country (OpenSpec 4.1)

**Files:**
- Create: `web/src/regions.json`, `web/src/formats.ts`, `web/src/formats.test.ts`
- Modify: `web/src/{format.ts,format.test.ts}`, `web/scripts/check-texts.ts`

**Interfaces:**
- Produces:
  - `type Personal = { firstDay?: 1 | 6 | 7; dates?: DateStyle; hours?: 12 | 24; numbers?: NumberStyle }`
  - `formatsFor(language: string, region: string, personal?: Personal): Formats`, with `number(value: number): string`, `date(day: Date, form: Intl.DateTimeFormatOptions): string`, `time(moment: Date): string` and `firstDay: number`, from 1 for Monday to 7 for Sunday
  - `regions: readonly string[]` and `deviceRegion(languages: readonly string[]): string`
  - `formatText(message, formats, values)`, whose values may be a `Date`

How a country's formats are found: the locale is the app's language in that country if it is spoken there, or else the country's first language, so `fr` with Canada is `fr-CA`, and `en` with France is `fr-FR`. Numbers, times and dates in digits use it. A date with words uses the app's language: its variant that puts day, month and year in the country's order if there is one, or else the language as it is.

A personal choice replaces the country's for its part alone:

| Part | Choices |
|---|---|
| `dates` | 28/12/2026, 12/28/2026, 2026-12-28, 28.12.2026 |
| `hours` | 14:30, 2:30 PM |
| `numbers` | 1 000,5; 1,000.5; 1.000,5; 1'000.5 |
| `firstDay` | Monday, Saturday, Sunday |

A date with words takes the order of day, month and year from the choice of dates, by the same rule as for a country.

The device's country is the first one named by the browser's languages and known here. A language without a country stands for its main one (`fr`: France, `en`: United States). When none is known, it is the one of the app's language.

- [ ] **Step 1: Write the failing tests** (`node --test`)

```ts
test("English with the format of France", …)
// "Monday 28 December", "28/12/2026", "14:30", "1 000,5" (with the space that does not break), firstDay 1
test("English with the format of the United States", …)
// "Monday, December 28", "12/28/2026", "2:30 PM", "1,000.5", firstDay 7
test("French with the format of the United States keeps French dates in words", …)
// "lundi 28 décembre", "12/28/2026", "1,000.5"
test("a country with several languages uses the one of the app", …)      // Canada, Switzerland, Belgium
test("the first day of the week is the one that the browser's data gives", …) // every country, against Intl
test("a personal choice changes its part alone", …)
// Spain with firstDay 7: the rest as in Spain; France with dates 12/28/2026, in English: "Monday, December 28"; Spain with hours 12: "2:30 PM"
test("the device's country", …)
// ["fr-CA"]: CA; ["fr"]: FR; ["ja-JP", "de-AT"]: AT; ["ja-JP"] with the app in English: US
test("counts and dates in a text follow the country", …)
// "{count, plural, one {# chore} other {# chores}}" with 1200: "1 200 chores" for France, "1,200 chores" for the United States
// "{day, date, ::EEEEdMMMM}": as above
```

- [ ] **Step 2: See them fail.**
- [ ] **Step 3: Implement.** `intl-messageformat` takes its number and date formats from the `formatters` it is given. `Intl` objects are kept once made, as making one is slow. Spaces that `Intl` returns are left as they are.
- [ ] **Step 4: See everything pass.**
- [ ] **Step 5: Commit** `feat(web): add formats of a country`

### Task 2: Choosing language and country (OpenSpec 4.1)

**Files:**
- Create: `web/src/region.ts`, `web/src/parts/{Choices,Select}.tsx` with their modules, `web/e2e/settings.spec.ts`
- Modify: `web/src/{language.ts,main.tsx}`, `web/src/screens/Household.tsx` and its module, `web/src/shell/Shell.tsx`, both language files, `web/scripts/check-texts.ts`, `web/e2e/{language,privacy,pages}.spec.ts`

**Interfaces:**
- Consumes: `formatsFor`, `regions`, `deviceRegion`, `keep`, `kept`, `followOtherTabs`
- Produces:
  - `useLanguage(): [chosen: string | null, choose: (language: string | null) => void]` and `useRegion()` in the same form; `null` is "Same as device"
  - `useFormats(): Formats`
  - `<Choices legend={Text} name options={{ value, label: Text, lang? }[]} value onChange>`, taken out of Household, and `<Select label={Text} …>` in the same form

| English | French |
|---|---|
| Language (a section of Household) | Langue |
| Dates and numbers (a section of Household) | Dates et nombres |
| Country (the label of the list) | Pays |
| Same as device (already there) | Comme l’appareil |
| Monday 28 December, 28/12/2026, 14:30, 1 000,5. Weeks start on Monday. | lundi 28 décembre, 28/12/2026, 14:30, 1 000,5. Les semaines commencent le lundi. |

The last line is an example under the list. It is made from the day itself, 14:30 and 1000.5, and follows the choice at once.

"What this server knows": "Your choice of appearance, which stays on this device." becomes "Your choices of appearance, dates and numbers, which stay on this device." / « Vos choix d’apparence, de dates et de nombres, qui restent sur cet appareil. » The language is not among them: the server can see it from what a device asks for, as the page already says.

- [ ] **Step 1: Write the failing tests**

```ts
test("choosing French changes every text at once, and lasts", …)
// Household, tab title, navigation, html lang, the name of the display switch; still French after reopening
test("Same as device gives the decision back to the browser", …)
test("each language is named in its own words, and marked as such", …)   // "Français" has lang="fr"
test("English with the format of France, and of the United States", …)   // the two scenarios, on the example line
test("countries are listed by their names in the language of the app", …) // "Allemagne" before "Autriche"; sorted as French sorts
test("an open notice and another tab follow the language", …)
test("a language whose file is gone from the server still arrives", …)
// the file answers 404 after an upgrade: the page loads again by itself, in the chosen language
test("both choices work without storage until the page closes", …)
test("only the file of the chosen language is asked for", …)             // service worker blocked
```

- [ ] **Step 2: See them fail.**
- [ ] **Step 3: Implement.** The language file is loaded before anything changes, so that no text is missing in between. If that fails, the choice is kept and the page loads once more; if it fails again, the app stays in English. `language.name` leaves the language files, as `Intl.DisplayNames` gives the name; the first letter becomes a capital by the rules of that language. `check-texts.ts` also refuses a file name that is not in its usual form, such as `pt-br.json` for `pt-BR.json`, and code outside `formats.ts` that uses `Intl.DateTimeFormat`, `Intl.NumberFormat` or `toLocale…String`.
- [ ] **Step 4: See everything pass** with `cargo xtask check`.
- [ ] **Step 5: Commit** `feat(web): add language and country settings`

### Task 3: Personal formats (OpenSpec 4.1)

**Files:**
- Create: `web/src/screens/Formats.tsx` with its module, `web/e2e/formats.spec.ts`
- Modify: `web/src/region.ts`, `web/src/screens/Household.tsx`, both language files

**Interfaces:**
- Consumes: `Personal`, `formatsFor`, `<Select>`, `useRegion`, `keep`, `kept`
- Produces: `usePersonal(): [Personal, (change: Partial<Personal>) => void]`; `useFormats()` includes the personal choices

Under the country, a part that opens and closes, "Personalise". It is open when something in it was changed. Four lists:

| English | French | Choices |
|---|---|---|
| Personalise | Personnaliser | |
| First day of the week | Premier jour de la semaine | Spain: Monday, then Monday, Saturday, Sunday |
| Short dates | Dates courtes | Spain: 28/12/2026, then the four |
| Time | Heure | Spain: 14:30, then the two |
| Numbers | Nombres | Spain: 1000,5, then the four |

The first choice names the country in force and what it gives, as a text "{country}: {example}" / « {country}\u00a0: {example} ». It is what applies until one chooses, and the way back.

- [ ] **Step 1: Write the failing tests**

```ts
test("weeks can start on Sunday in Spain, and nothing else changes", …)       // the example line, before and after
test("a personal choice stays when another country is chosen", …)
test("the first choice gives the part back to the country", …)
test("each part changes the example and the date in words at once", …)
test("personal choices last, reach another tab, and work without storage", …)
test("a kept value that is no choice counts as none", …)
test("the part is open when something was changed, and works with the keyboard", …)
```

- [ ] **Step 2: See them fail.**
- [ ] **Step 3: Implement.** Each choice is kept under a name of its own.
- [ ] **Step 4: See everything pass** with `cargo xtask check`.
- [ ] **Step 5: Commit** `feat(web): add personal formats`

### Task 4: Today's date in the header (OpenSpec 4.1)

**Files:**
- Create: `web/src/shell/Today.tsx` with its module, `web/src/day.ts`, `web/e2e/today.spec.ts`
- Modify: `web/src/shell/Header.tsx` and its module, both language files

**Interfaces:**
- Consumes: `useText`, with the text `"header.today": "{today, date, ::EEEEdMMMM}"`
- Produces: `useDay(): Date`, the day it is now on this device

As in the prototype: beside the name from 900 pixels, under it below that, in `--ink-soft`, with a capital first letter. It is a `<time>` with the day in its `datetime`.

- [ ] **Step 1: Write the failing tests,** with Playwright's clock

```ts
test("the header says which day it is, in the language and format chosen", …)
// "Monday 28 December", "Lundi 28 décembre", "Monday, December 28"
test("the date changes at midnight", …)                       // also on the days when the clocks change
test("the date is right when the page comes back after a night", …) // timers stood still; the page becomes visible
test("the longest date leaves room for the switch on a phone", …)   // "Mercredi 30 septembre", 320 px
```

- [ ] **Step 2: See them fail.**
- [ ] **Step 3: Implement.** One timer to the next midnight, and a look at the clock when the page becomes visible.
- [ ] **Step 4: See everything pass;** the look checks cover the new text on every screen.
- [ ] **Step 5: Commit** `feat(web): show today's date`

### Task 5: Room for longer texts (OpenSpec 4.2)

**Files:**
- Create: `web/e2e/longer.ts`, `web/e2e/longer.spec.ts`, `web/scripts/longer.test.ts`
- Modify: whatever the test shows to be too narrow

**Interfaces:**
- Produces: `longer(texts: Record<string, string>): Record<string, string>`: each English text at least 40% longer, between ⟦ and ⟧. Words grow too, not only their number: "Today" becomes "⟦Toodaay⟧". Values, plural forms and formats stay as they are.

The browser tests answer the request for the French file with it.

- [ ] **Step 1: Write the failing tests**

```ts
test("every text is at least 40% longer and still a valid message", …)   // node --test
test("every screen has room for longer texts", …)
// each address, Household with its closed part open, and both notices, 360 px, both displays: no text cut off, nothing scrolls sideways, every link and control reachable
test("every visible text comes from the language files", …)
// each visible text and accessible name is between ⟦ and ⟧, except the product's name, names of languages and countries, dates and numbers
```

- [ ] **Step 2: See them fail,** or show that they can: write a text into a component, and give the navigation `white-space: nowrap`. Undo.
- [ ] **Step 3: Correct what is too narrow.** On phones the navigation may take two rows.
- [ ] **Step 4: Commit** `test(web): check room for longer texts`

### Task 6: Contributing a language (OpenSpec 4.3)

**Files:**
- Modify: `CONTRIBUTING.md`, `README.md`, `openspec/changes/add-app-foundation/tasks.md`

- [ ] **Step 1: Write the guide.** A section "How to add a language" for people who do not program: copy `en.json` on GitHub's website, name it after the language, translate, open a pull request; what the checks say and how to answer; values and plural forms with two examples; how to look at the result. A short part for programmers: how to add a country.
- [ ] **Step 2: Try it as written** with a temporary, complete Spanish file and no change of code: the checks pass; with one text missing they name it; Spanish is among the languages as "Español" with `lang="es"`; dates and plurals are right; it is kept for opening without the network. Put the output in the report and remove the file.
- [ ] **Step 3: Tick group 4** in `tasks.md`.
- [ ] **Step 4: Commit** `docs: explain how to add a language`

---

## Notes for later changes

Written into the specs together with this plan, so that they are not forgotten:
- `add-app-foundation` 5.5: try the installed app on a real iPhone and Android phone over HTTPS.
- `add-chores` 3.1: chalk colours on the whiteboard, which today are too pale for a strike.
- `add-offline-sync` 3.3: an installed app that is only brought back to the front also looks for a new version.
