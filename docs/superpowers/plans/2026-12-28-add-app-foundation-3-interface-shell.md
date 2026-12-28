# Interface Shell Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The app opens on its five areas in English or French, looks like the approved prototype on a blackboard or a whiteboard, installs on phones and computers, and starts without waiting for the network.

**Architecture:** React draws a header, the navigation and one screen. One list names every screen, and both the app and the automated checks read it, so a new screen is checked without anyone thinking of it. Every text comes from a translation file. Colours, typefaces, sizes and spacing are CSS variables in one file, and each component has a style file of its own that cannot reach another. A small service worker keeps one complete build on the device and answers from it first.

**Tech Stack:** React 19, Vite 8, TypeScript 7, Playwright 1.66. New: `intl-messageformat` 13 (texts with counts, 10 kB compressed), `@fontsource-variable/inter` 6 and `@fontsource-variable/caveat` 6 (typefaces). Checks only, not shipped: `@axe-core/playwright` 4, `stylelint` 18 with `stylelint-declaration-strict-value` 1.

**Spec:** `openspec/changes/add-app-foundation/`: `design.md`, `specs/app-shell/spec.md`, "Correct plurals" and "Complete translations" in `specs/localization/spec.md`, "What this server knows" in `specs/privacy/spec.md`, "Insecure setup warning" and "Source code offer" in `specs/self-hosting/spec.md`, and group 3 of `tasks.md`.

## Global Constraints

- Two typefaces: Caveat for headings and members' names only, Inter for everything else. Four text sizes: 48 px (40 px on phones), 30, 18 and 15. Inter in weights 400 and 600, Caveat in 700.
- No cards, shadows or decoration. Colour belongs to members and lateness; everything else is ink on board.
- Phones: up to 719 px wide.
- Every screen meets WCAG 2.2 AA. Main touch targets measure at least 44 by 44 pixels. Colour is never the only signal.
- The browser loads everything from its own server. The existing content security policy stays as it is: no inline script or style, no `data:` file.
- No visible text in program code, including what only screen readers say. Every text ships in English and French in the same task.
- No literal colour, size, spacing or typeface outside `tokens.css`. No style reaches beyond its component. Directions are "start" and "end", never "left" and "right".
- Nothing the app keeps on the device is needed to run it: blocked or emptied storage never breaks a screen.
- Commits and pull request titles follow Conventional Commits, one line only: no body, no footer, no co-author line.

## Review Focus

1. The server was upgraded while a phone still holds the earlier build: the next opening uses the new one, and files of two builds never mix. (Task 5)
2. The browser refuses storage, as some private windows do: every screen works, and the display choice only lasts until the page closes. (Task 4)
3. An address that does not exist, such as an old bookmark: the app says so, and the navigation still works. (Task 3)
4. Text enlarged to 200%, or a screen 320 pixels wide, in French as in English: every area can still be read and reached, and nothing scrolls sideways. (Task 3)
5. The server cannot be reached, or answers extremely slowly: the app opens as usual from the device. (Task 5)

## Decisions to review

| Decision | Why | Instead of |
|---|---|---|
| A service worker of our own, about 60 lines | Everything it does can be read and tested here | A plugin with a larger library behind it |
| The app always opens from the device; a new version is fetched meanwhile and used at the next opening | Opening never waits, and nobody is interrupted | Asking the server first, or a "new version" message |
| Addresses such as `/calendar` through a small module of our own | Seven fixed addresses need no library | A routing library |
| The display choice is kept on the device, not in an account | It suits the room and the screen, and it is the first thing drawn | Syncing it |
| The HTTP warning can be closed, and returns at the next opening | It stays useful without covering the app | A warning that never leaves |
| The iPhone hint can be closed for good | It is advice, not a warning | Showing it again |
| CSS Modules: `Today.tsx` has its `Today.module.css` beside it | Names are made unique by the build, so a change stays where it is made. Built into Vite | Utility classes in the markup, or styles written in TypeScript, which the content security policy would refuse |
| Automated checks refuse a literal value or a style that reaches too far | "Easy to change" stays true with many contributors | A sentence in the guide |
| Translations and their checks come first, before any screen (from group 4) | The proposal asks for it: adding them afterwards means revisiting every screen | English now, French later |
| Until group 4 adds the choice, the app follows the browser's language | It is already the rule for a first visit | Bringing the settings forward too |
| Today's date under the name waits for group 4 | Its form depends on the regional format that group 4 adds | A date in a fixed format |
| The version becomes `0.1.0-dev` until the first release | About must link to the matching source: `main` for a `-dev` version, the tag `v0.1.0` afterwards | A link that leads nowhere today |
| Owners set another source link with `RITOURNELLE_SOURCE` | The licence asks it of those who offer a changed version | Changing the code for it |

The icon is chosen separately. Only Task 5 waits for it.

## Files

| File | Responsibility |
|---|---|
| `web/src/languages/{en,fr}.json` | Every visible text, by name; a new language is a new file |
| `web/src/language.ts` | Choosing and loading a language, and giving a text by its name |
| `web/scripts/check-texts.ts` | Refuses incomplete languages and hard-coded texts |
| `web/src/styles/tokens.css` | Every colour, typeface, size, weight, spacing, radius and width |
| `web/src/styles/base.css` | What plain elements look like; the only other style that is not a module |
| `web/stylelint.config.js` | Refuses literal values and styles that reach beyond their component |
| `web/src/parts/<Name>.tsx` and `<Name>.module.css` | Building blocks used by several screens: `Button`, `Link`, `Page`, `Notice` |
| `web/src/shell/{Shell,Header,Navigation,Notices}.tsx`, each with its module | What surrounds every screen |
| `web/src/screens/<Name>.tsx`, with a module only when needed | One per screen |
| `web/src/screens.ts` | The list of screens |
| `web/src/address.ts` | The current address, and moving between addresses |
| `web/src/display.ts`, `web/public/display.js` | Blackboard or whiteboard; the second applies it before the first paint |
| `web/src/device.ts` | What is kept on the device; survives refused storage |
| `web/src/service-worker.ts`, `web/src/offline.ts` | The build kept on the device, and starting that |
| `web/icon.svg`, `web/public/icons/*.png`, `web/public/app.webmanifest` | Installing |
| `web/e2e/{language,look,areas,display,offline,notices,pages}.spec.ts` | Browser tests |

---

### Task 1: Texts in English and French (OpenSpec 3.1)

**Files:**
- Create: `web/src/languages/{en,fr}.json`, `web/src/language.ts`, `web/scripts/check-texts.ts`, `web/e2e/language.spec.ts`
- Modify: `web/src/{main.tsx,App.tsx}`, `web/biome.json`, `web/package.json`, `web/package-lock.json`, `web/tsconfig.json`, `CONTRIBUTING.md`

**Interfaces:**
- Produces:
  - `type TextName = keyof typeof en`, so that TypeScript refuses a name that does not exist
  - `useText(): (name: TextName, values?: Record<string, string | number>) => string`
  - `startLanguage(): Promise<void>`, awaited before the first drawing; sets `lang` on the page
  - `languages: readonly string[]`, made from the files present

Names are grouped by place, such as `today.empty`; `language.name` holds the language's own name, "English" or "Français". Texts use the ICU message format:

```json
"chores.count": "{count, plural, one {# chore} other {# chores}}"
"chores.count": "{count, plural, one {# tâche} other {# tâches}}"
```

The app takes the first language of the browser that it has, `fr` for `fr-CA`, and English otherwise. English is part of the first file loaded; another language is a file of its own, so only one is downloaded.

- [ ] **Step 1: Write the failing tests.** In `language.spec.ts`:

```ts
test("the app speaks the browser's language", …)          // fr-FR and fr-CA: French, lang="fr"; de-DE: English
test("the first supported language wins", …)              // de, fr, en: French
test("counts follow the rules of the language", …)        // 0, 1, 2: "0 chores 1 chore 2 chores"; "0 tâche 1 tâche 2 tâches"
test("the app falls back to English when the file cannot load", …)
```

For `check-texts.ts`, with small files made by the test (`node --test`):

```ts
test("names a text that a language lacks", …)             // "fr.json lacks today.empty"
test("names a text that English does not have", …)
test("refuses a text that is empty or cannot be read", …)  // "{count, plural, one {#}}": no "other"
test("refuses different values", …)                       // {count} in English, {number} in French
test("refuses a missing plural form", …)                  // each form the language uses for 0 to 1000
test("refuses a visible text in program code", …)         // aria-label="Close", alt, title, placeholder
```

- [ ] **Step 2: See them fail.**
- [ ] **Step 3: Implement.** Vite's `import.meta.glob` finds the files, so a new language needs no code. Biome's `noJsxLiterals` (with `noStrings`) refuses text between tags, and `check-texts.ts` the attributes. Both run in `npm run lint`, and so in `cargo xtask check`.
- [ ] **Step 4: Prove the checks.** One at a time: remove a French text, write a word between two tags, write an `aria-label`. Each time `cargo xtask check` fails and names the place. Undo.
- [ ] **Step 5: Guide.** `CONTRIBUTING.md`: how to add a text.
- [ ] **Step 6: Commit** `feat(web): add English and French texts`

### Task 2: Blackboard and whiteboard (OpenSpec 3.2)

**Files:**
- Create: `web/src/styles/{tokens,base}.css`, `web/stylelint.config.js`, `web/src/screens.ts`, `web/src/parts/{Page,Button}.tsx` with their modules, `web/e2e/look.spec.ts`
- Modify: `web/src/{main.tsx,App.tsx}`, `web/package.json`, `web/package-lock.json`, `CONTRIBUTING.md`

**Interfaces:**
- Consumes: `useText`
- Produces:
  - `screens: readonly { path: string; title: TextName; Screen: () => ReactNode }[]`. It holds `/` for now
  - `<Page title={TextName}>` draws a screen's heading and its content; `<Button>` has the variants `plain`, `outline` and `icon`
  - the variables of `tokens.css` (light, dark):

| Variable | Light | Dark | Use |
|---|---|---|---|
| `--board` | `#fff` | `#222a28` | Background |
| `--ink` | `#1b2422` | `#eef0ea` | Text |
| `--ink-soft` | `#56625d` | `#b9c2bd` | Secondary text |
| `--line` | `#cbd2ce` | `#4b5753` | Lines between things |
| `--edge` | `#8b9691` | `#7d8984` | Outline of controls |
| `--tint` | `#eef1ef` | `#2f3936` | Quiet surface |
| `--late` | `#b0265a` | `#f7b3c0` | Lateness |
| `--chalk-1` … `--chalk-6` | `#f2df8b #f1a6b4 #a8ccec #b9dfa2 #f5c491 #d0bff2` | the same | Members: strikes, bands, markers |
| `--name-1` … `--name-6` | `#7d5a00 #b0265a #1c5c9e #3a691d #984600 #6539ad` | `#f3e08c #f2a7b5 #a9cdec #bfe4a9 #f7c896 #d6c7f5` | Members' names |

| Variable | Value |
|---|---|
| `--size-1` … `--size-4` | 48 px (40 px on phones), 30, 18, 15, written in `rem` so that they follow the browser's text size |
| `--font-hand`, `--font-text` | Caveat, Inter, each with fallbacks |
| `--weight-text`, `--weight-strong`, `--weight-hand` | 400, 600, 700 |
| `--space-1` … `--space-6` | 4, 8, 12, 16, 24, 36 px |
| `--radius`, `--stroke`, `--touch`, `--width` | 6 px, 1 px, 44 px, 1240 px |

- [ ] **Step 1: Write the failing checks.** In `look.spec.ts`, on each entry of `screens`, on both displays, in both languages, at 360 and 1280 pixels:

```ts
test("every text uses the two typefaces, four sizes and their weights", …)
// each visible text: its size is one of the four; its first typeface is Inter (400 or 600) or Caveat (700)
test("Caveat appears only in headings and members' names", …)
// a text in Caveat is inside h1, h2 or [data-member]
test("the typefaces come from this server and are really used", …)
// document.fonts has loaded both; font files were requested from localhost only
test("the screen has no accessibility fault", …)
// axe with the tags wcag2a, wcag2aa, wcag21a, wcag21aa, wcag22aa finds nothing
test("every colour can be read on its board", …)
// --ink, --ink-soft, --late and --name-*: at least 4.5 to 1 on --board; --edge: at least 3 to 1
```

- [ ] **Step 2: See them fail.** Expected: the browser's own typeface and sizes, and missing variables.
- [ ] **Step 3: Implement.** Colours use `light-dark()`, and `color-scheme` on the root decides. Both typefaces keep all the alphabets they come with; the browser fetches only those it shows.
- [ ] **Step 4: Refuse what would make a change hard.** `stylelint` runs in `npm run lint`:

| In a component's style | Answer |
|---|---|
| A literal colour, size, weight, typeface, spacing or radius | Refused; `0`, `none`, `inherit`, `transparent` and `currentColor` are allowed |
| `h1 { … }`, `* { … }`, `#name { … }`, `:global(…)` | Refused: it would reach other components |
| `margin-left`, `right`, `text-align: left` | Refused: "start" and "end" work for every writing direction |
| `!important` | Refused |
| A screen width other than `(width < 720px)` and `(width >= 720px)` | Refused |

- [ ] **Step 5: Prove the checks.** One at a time: break each row of that table, give a paragraph an Inter weight of 500 through the tokens, and lighten `--ink-soft` to `#9aa5a0`. Each time a check fails and names the place. Then change `--ink` and `--font-hand` in `tokens.css` alone and see the whole page follow. Undo.
- [ ] **Step 6: Guide.** `CONTRIBUTING.md`: where a look is changed, and how to add a component and a screen.
- [ ] **Step 7: Commit** `feat(web): add blackboard and whiteboard design`

### Task 3: Five areas (OpenSpec 3.3)

**Files:**
- Create: `web/src/address.ts`, `web/src/parts/Link.tsx`, `web/src/shell/{Shell,Header,Navigation}.tsx` with their modules, `web/src/screens/{Today,Calendar,History,Chores,Household,Missing}.tsx`, `web/e2e/areas.spec.ts`
- Modify: `web/src/{App.tsx,screens.ts}`, both language files, `web/e2e/{core,privacy}.spec.ts`

**Interfaces:**
- Consumes: `screens`, `useText`, `<Page>`, the CSS variables
- Produces: `useAddress(): string`; `<Link to={path}>`, a real `<a href>`; an optional `area: true` in an entry of `screens` puts it in the navigation

| Address | English | French | Text until its feature exists |
|---|---|---|---|
| `/` | Today | Aujourd’hui | No chores yet. / Aucune tâche pour l’instant. |
| `/calendar` | Calendar | Calendrier | Nothing planned yet. / Rien de prévu pour l’instant. |
| `/history` | History | Historique | Nothing done yet. / Rien de fait pour l’instant. |
| `/chores` | Chores | Tâches | No chores yet. / Aucune tâche pour l’instant. |
| `/household` | Household | Foyer | No members yet. / Aucun membre pour l’instant. |

Addresses stay the same in every language, so that a link works for everyone.

From 720 pixels, the navigation is in the header beside the name. On phones it stays at the bottom, above the area that the phone reserves for itself. The current area has `aria-current="page"`, bolder text and an underline. The page's version moves to Household until Task 6.

- [ ] **Step 1: Write the failing tests**

```ts
test("each area opens in one tap and is marked as the current one", …)
// from every area to every other; exactly one aria-current; the address and the tab's title change
test("an area opens from its address, and Back returns to the one before", …)
test("the areas work with only a keyboard", …)
// Tab reaches all five in the order shown, with a visible outline; Enter opens; the focus is then on the h1
test("a link opens in a new tab when asked", …)          // Ctrl or Cmd with a click
test("an address that does not exist says so", …)        // /nowhere: "This page does not exist." / "Cette page n’existe pas."
test("nothing is cut off or scrolls sideways", …)        // 320 and 360 px, and 360 px with text at 200%, in both languages
test("touch targets measure at least 44 by 44 pixels", …) // every link and control, except links inside a sentence
```

`privacy.spec.ts` now opens every entry of `screens`, not only the first page.

- [ ] **Step 2: See them fail.**
- [ ] **Step 3: Implement** with `history.pushState` and the `popstate` event.
- [ ] **Step 4: See everything pass** with `cargo xtask check`; the checks of Tasks 1 and 2 now cover six screens.
- [ ] **Step 5: Commit** `feat(web): add navigation between areas`

### Task 4: Display switch (OpenSpec 3.4)

**Files:**
- Create: `web/public/display.js`, `web/src/{display.ts,device.ts}`, `web/e2e/display.spec.ts`
- Modify: `web/index.html`, `web/src/shell/Header.tsx` and its module, `web/src/screens/Household.tsx`, both language files

**Interfaces:**
- Produces:
  - `type Display = "dark" | "light" | "device"`; `useDisplay(): [Display, (display: Display) => void]`
  - `keep(name: string, value: string | null): void` and `kept(name: string): string | null`, which never throw. Names on the device start with `ritournelle.`
  - `data-display="dark"` or `"light"` on the root, absent for "Same as device"

| English | French |
|---|---|
| Switch to whiteboard, Switch to blackboard (one button in the header) | Passer au tableau blanc, Passer au tableau noir |
| Appearance (a section of Household) | Apparence |
| Blackboard, Whiteboard, Same as device | Tableau noir, Tableau blanc, Comme l’appareil |

- [ ] **Step 1: Write the failing tests**

```ts
test("a first visit follows the device, also when it changes", …)
test("one tap switches from every main screen", …)
test("the choice survives reopening, whatever the device says", …)
test("Same as device gives the decision back", …)
test("the first paint already has the chosen display", …)
// device dark, choice light, every script under /assets/ blocked: the page is already the whiteboard
test("the app works when the browser refuses storage", …)
// localStorage throws: all five areas open, and the switch works until the page closes
test("two open tabs agree", …)
```

- [ ] **Step 2: See them fail.**
- [ ] **Step 3: Implement.** The policy refuses inline scripts, so `index.html` loads `/display.js` as an ordinary script in its head. It also sets the browser's own bar (`theme-color`) to the board's colour.
- [ ] **Step 4: See everything pass.**
- [ ] **Step 5: Commit** `feat(web): add display switch`

### Task 5: Install and open without waiting (OpenSpec 3.5)

**Files:**
- Create: `web/icon.svg`, `web/public/app.webmanifest`, `web/public/icons/*.png`, `web/scripts/icons.ts`, `web/src/{service-worker.ts,offline.ts}`, `web/e2e/{offline.spec.ts,builds.ts}`
- Modify: `web/index.html`, `web/vite.config.ts`, `web/src/main.tsx`, `web/playwright.config.ts`, `web/package.json`, `.dockerignore`, `docs/hosting.md`

**Interfaces:**
- Produces: `/service-worker.js` with the list of files and a version made from their content; `/app.webmanifest`

Manifest: `name` and `short_name` "Ritournelle", `id`, `start_url` and `scope` "/", `display` "standalone", both colours `#222a28`, icons of 192 and 512 pixels, and a 512 one with `purpose` "maskable". `index.html` names a 180-pixel icon for Apple devices. The owner has chosen the icon before this task starts. The PNG files are drawn from `web/icon.svg` by `npm run icons` and are part of the repository.

What the service worker answers:

| Request | Answer |
|---|---|
| Opening any address of the app | `index.html` from the device |
| A file of the build | From the device |
| A typeface for another alphabet | From the server the first time, then from the device |
| `/api/…`, another site, or any method but `GET` | Not touched |

- [ ] **Step 1: Write the failing tests.** Service workers are off in the other tests, so that these stay about the server. `builds.ts` serves a copy of `web/dist` on a free port, which a test can change or stop.

```ts
test("a browser accepts to install the app", …)
// Page.getInstallabilityErrors is empty, in a lasting profile; each icon has the size it claims
test("once visited, the app opens within 2 seconds on a slow phone and network", …)
// processor slowed 4 times, 5 seconds of delay per request: the heading shows in under 2000 ms
test("the app opens when the server cannot be reached", …)    // every area, and the shared rules load
test("a new build is used at the next opening", …)
// change the copy; open (still the earlier build), open again (the new one); no request failed
test("a build cut off while downloading is not used", …)
// one file answers 500: the earlier build still opens, and the next try succeeds
test("answers of the server's own interface are never kept", …) // /api/health reaches the server each time
```

- [ ] **Step 2: See them fail.** Record the time of the second test without a service worker.
- [ ] **Step 3: Implement.** A Vite plugin in `vite.config.ts` writes the list. Each version has a cache of its own, filled completely or not at all, and the earlier one is deleted when the new one takes over. That happens when the app opens and finds a complete new build waiting. Nothing starts under the development server or without HTTPS.
- [ ] **Step 4: Check that the container contains it all.** The Dockerfile builds the page itself, so `.dockerignore` must let every new file in.
- [ ] **Step 5: Guide.** `docs/hosting.md`: after an upgrade, open the app twice to see the new version.
- [ ] **Step 6: See everything pass,** then commit `feat(web): make the app installable`

### Task 6: Notices and plain pages (OpenSpec 3.6)

**Files:**
- Create: `web/src/screens/{About,ServerKnows}.tsx`, `web/src/shell/Notices.tsx`, `web/src/parts/Notice.tsx` with their modules, `web/e2e/{notices,pages}.spec.ts`
- Modify: `web/src/shell/Shell.tsx`, `web/src/screens.ts`, `web/src/screens/Household.tsx`, both language files, `web/e2e/core.spec.ts`, `web/playwright.config.ts`, `crates/server/src/{main,web}.rs`, `Cargo.toml`, `Cargo.lock`, `compose.yaml`, `.env.example`, `docs/hosting.md`, `CONTRIBUTING.md`, `openspec/changes/add-app-foundation/tasks.md`

**Interfaces:**
- Consumes: `keep`, `kept`, `screens`, `loadCore`
- Produces: addresses `/about` and `/server-knows`, both linked from Household
  - setting `RITOURNELLE_SOURCE`, also `--source`: an address starting with `https://` or `http://`; anything else stops the server with a message
  - `GET /api/about` answers `{"source": "<address>"}`. Without the setting, it is `https://github.com/VKrebs/ritournelle/tree/` followed by `main` for a `-dev` version, or by the version's tag

**Texts**

HTTP warning, on every screen, when the browser does not consider the page secure:

> This address is not protected by HTTPS. Passkeys, notifications and offline use will not work. The person who runs this server can turn HTTPS on.
>
> Cette adresse n’est pas protégée par HTTPS. Les clés d’accès, les notifications et l’utilisation hors ligne ne fonctionneront pas. La personne qui gère ce serveur peut activer HTTPS.

iPhone and iPad hint, when Apple's browser says that the app is not installed (`navigator.standalone === false`):

> Keep Ritournelle at hand: open the Share menu, then choose "Add to Home Screen".
>
> Gardez Ritournelle à portée de main : ouvrez le menu Partager, puis choisissez « Sur l’écran d’accueil ».

About: the version; "Ritournelle is free software under the GNU Affero General Public License, version 3."; a link "Source code of this version"; a link to "What this server knows".

In French: « Ritournelle est un logiciel libre, sous licence publique générale GNU Affero, version 3. », « Code source de cette version », « Ce que sait ce serveur ».

What this server knows, true for this version:

> **What it can read**
> - The network address, browser and language of each device, while it answers that device. It writes none of this down.
> - The day it was set up.
>
> **What it cannot read**
> - Anything about your household. This version has no accounts, and nothing you enter leaves this device.
> - Your choice of appearance, which stays on this device.
>
> **What optional features change**
> - There are none yet.
>
> A hosting company or a proxy in front of the server also sees the network addresses.

> **Ce qu’il peut lire**
> - L’adresse réseau, le navigateur et la langue de chaque appareil, pendant qu’il lui répond. Il n’en garde aucune trace.
> - Le jour de son installation.
>
> **Ce qu’il ne peut pas lire**
> - Quoi que ce soit sur votre foyer. Cette version n’a pas de comptes, et rien de ce que vous saisissez ne quitte cet appareil.
> - Votre choix d’apparence, qui reste sur cet appareil.
>
> **Ce que changent les fonctions facultatives**
> - Il n’y en a pas encore.
>
> Un hébergeur ou un serveur intermédiaire placé devant ce serveur voit aussi les adresses réseau.

- [ ] **Step 1: Write the failing tests**

```ts
test("the app warns when it is reached without HTTPS", …)
// Chrome sends http://ritournelle.test:4179 to this machine: the three features are named;
// closing hides it on every screen; opening the app again shows it
test("no warning on localhost", …)
test("an iPhone shows how to install, until told not to", …)   // still closed after reopening
test("an installed app and other browsers show no hint", …)    // standalone true, and absent
test("a notice covers neither the screen nor the navigation", …) // 360 px, both notices at once, both languages
test("About shows version, licence and the source that the server names", …)
test("About still shows licence and source without the server or the shared rules", …)
// the source last seen on this device, or the project's own address
test("What this server knows opens from its address, without an account", …)
```

In Rust:

```rust
#[test] fn the_source_matches_the_version()          // 0.1.0-dev: …/tree/main; 0.1.0: …/tree/v0.1.0
#[tokio::test] async fn an_owner_can_name_another_source()
#[test] fn a_source_that_is_not_a_web_address_is_refused()   // "javascript:…", "example.org"
```

- [ ] **Step 2: See them fail.**
- [ ] **Step 3: Implement.** The guides tell people who offer a changed version to set `RITOURNELLE_SOURCE`, as the licence asks.
- [ ] **Step 4: Verify each statement** of "What this server knows" against a real data folder, a backup and a log at the level `trace`. Put what was looked at in the report.
- [ ] **Step 5: See everything pass** with `cargo xtask check`, and tick group 3 in `tasks.md`.
- [ ] **Step 6: Commit** `feat: add notices, About and server page`

---

## After the last task

The whole branch gets one review. Then the owner tries it on a real iPhone and Android phone over HTTPS, which no automated test here replaces: installing, the icon, the navigation above the phone's own bar, and opening in flight mode.
