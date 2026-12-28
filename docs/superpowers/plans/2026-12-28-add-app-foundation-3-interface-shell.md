# Interface Shell Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The app opens on its five areas, looks like the approved prototype on a blackboard or a whiteboard, installs on phones and computers, and starts without waiting for the network.

**Architecture:** React draws a header, the navigation and one screen. One list names every screen, and both the app and the automated checks read it, so a new screen is checked without anyone thinking of it. Colours, typefaces and sizes are CSS variables in one file. A small service worker keeps one complete build on the device and answers from it first.

**Tech Stack:** React 19, Vite 8, TypeScript 7, Playwright 1.66. New: `@fontsource-variable/inter` 6 and `@fontsource-variable/caveat` 6 (typefaces), `@axe-core/playwright` 4 (accessibility checks, not shipped).

**Spec:** `openspec/changes/add-app-foundation/`: `design.md`, `specs/app-shell/spec.md`, "What this server knows" in `specs/privacy/spec.md`, "Insecure setup warning" and "Source code offer" in `specs/self-hosting/spec.md`, and group 3 of `tasks.md`.

## Global Constraints

- Two typefaces: Caveat for headings and members' names only, Inter for everything else. Four text sizes: 48 px (40 px on phones), 30, 18 and 15. Inter in weights 400 and 600, Caveat in 700.
- No cards, shadows or decoration. Colour belongs to members and lateness; everything else is ink on board.
- Phones: up to 719 px wide.
- Every screen meets WCAG 2.2 AA. Main touch targets measure at least 44 by 44 pixels. Colour is never the only signal.
- The browser loads everything from its own server. The existing content security policy stays as it is: no inline script or style, no `data:` file.
- Every visible text is in `web/src/texts.ts`, in English. Group 4 turns that file into translations and adds French.
- Nothing the app keeps on the device is needed to run it: blocked or emptied storage never breaks a screen.
- Commits and pull request titles follow Conventional Commits, one line only: no body, no footer, no co-author line.

## Review Focus

1. The server was upgraded while a phone still holds the earlier build: the next opening uses the new one, and files of two builds never mix. (Task 4)
2. The browser refuses storage, as some private windows do: every screen works, and the display choice only lasts until the page closes. (Task 3)
3. An address that does not exist, such as an old bookmark: the app says so, and the navigation still works. (Task 2)
4. Text enlarged to 200%, or a screen 320 pixels wide: every area can still be read and reached, and nothing scrolls sideways. (Task 2)
5. The server cannot be reached, or answers extremely slowly: the app opens as usual from the device. (Task 4)

## Decisions to review

| Decision | Why | Instead of |
|---|---|---|
| A service worker of our own, about 60 lines | Everything it does can be read and tested here | A plugin with a larger library behind it |
| The app always opens from the device; a new version is fetched meanwhile and used at the next opening | Opening never waits, and nobody is interrupted | Asking the server first, or a "new version" message |
| Addresses such as `/calendar` through a small module of our own | Seven fixed addresses need no library | A routing library |
| The display choice is kept on the device, not in an account | It suits the room and the screen, and it is the first thing drawn | Syncing it |
| The HTTP warning can be closed, and returns at the next opening | It stays useful without covering the app | A warning that never leaves |
| The iPhone hint can be closed for good | It is advice, not a warning | Showing it again |
| English only until group 4, which adds French to all of it at once | Writing translations twice would be wasted; nothing is released in between | French now, by other means |
| The version becomes `0.1.0-dev` until the first release | About must link to the matching source: `main` for a `-dev` version, the tag `v0.1.0` afterwards | A link that leads nowhere today |
| The icon: a handwritten R above a chalk ribbon (`web/icon.svg`) | The two signs of the app: blackboard and ribbon | To be judged with this plan |

## Files

| File | Responsibility |
|---|---|
| `web/src/tokens.css` | Colours, typefaces, sizes; nothing else defines them |
| `web/src/shell.css` | Layout of header, navigation, messages and plain pages |
| `web/src/screens.tsx` | The list of screens: address, title, component |
| `web/src/navigation.ts` | The current address, and moving between addresses |
| `web/src/Shell.tsx` | Header, navigation, messages, current screen |
| `web/src/screens/*.tsx` | One file per screen |
| `web/src/display.ts`, `web/public/display.js` | Blackboard or whiteboard; the second applies it before the first paint |
| `web/src/device.ts` | What is kept on the device; survives refused storage |
| `web/src/service-worker.ts`, `web/src/offline.ts` | The build kept on the device, and starting that |
| `web/src/texts.ts` | Every visible text |
| `web/icon.svg`, `web/public/icons/*.png`, `web/public/app.webmanifest` | Installing |
| `web/e2e/{look,areas,display,offline,messages,pages}.spec.ts` | Browser tests |

---

### Task 1: Blackboard and whiteboard (OpenSpec 3.1)

**Files:**
- Create: `web/src/{tokens.css,screens.tsx,texts.ts}`, `web/e2e/look.spec.ts`
- Modify: `web/src/{main.tsx,App.tsx}`, `web/package.json`, `web/package-lock.json`, `CONTRIBUTING.md`

**Interfaces:**
- Produces:
  - `screens: readonly { path: string; title: string; Screen: () => ReactNode }[]`. It holds `/` for now
  - CSS variables of `tokens.css`, with these values (light, dark):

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

Sizes are `--size-1` to `--size-4`, in `rem` so that they follow the browser's text size: 48 px (40 px on phones), 30, 18, 15.

- [ ] **Step 1: Write the failing checks.** Every check runs on each entry of `screens`, on both displays, at 360 and 1280 pixels:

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

- [ ] **Step 4: Prove the checks.** One at a time, give a paragraph 16 px, set it in Caveat, and lighten `--ink-soft` to `#9aa5a0`: each time a check fails and names the text or the colour. Undo.

- [ ] **Step 5: Guide.** `CONTRIBUTING.md` says where values live and how to add a screen.

- [ ] **Step 6: Commit** `feat(web): add blackboard and whiteboard design`

### Task 2: Five areas (OpenSpec 3.2)

**Files:**
- Create: `web/src/{navigation.ts,Shell.tsx,shell.css}`, `web/src/screens/{Today,Calendar,History,Chores,Household,Missing}.tsx`, `web/e2e/areas.spec.ts`
- Modify: `web/src/{App.tsx,screens.tsx,texts.ts}`, `web/e2e/{core,privacy}.spec.ts`

**Interfaces:**
- Consumes: `screens`, the CSS variables
- Produces: `useAddress(): string`; `<Link to={path}>`, a real `<a href>`; an optional `area: true` in an entry of `screens` puts it in the navigation

| Address | Area | Text until its feature exists |
|---|---|---|
| `/` | Today | No chores yet. |
| `/calendar` | Calendar | Nothing planned yet. |
| `/history` | History | Nothing done yet. |
| `/chores` | Chores | No chores yet. |
| `/household` | Household | No members yet. |

From 720 pixels, the navigation is in the header beside the name. On phones it stays at the bottom, above the area that the phone reserves for itself. The current area has `aria-current="page"`, bolder text and an underline. The page's version moves to Household until Task 5.

- [ ] **Step 1: Write the failing tests**

```ts
test("each area opens in one tap and is marked as the current one", …)
// from every area to every other; exactly one aria-current; the address and the tab's title change
test("an area opens from its address, and Back returns to the one before", …)
test("the areas work with only a keyboard", …)
// Tab reaches all five in the order shown, with a visible outline; Enter opens; the focus is then on the h1
test("a link opens in a new tab when asked", …)          // Ctrl or Cmd with a click
test("an address that does not exist says so", …)        // /nowhere: "This page does not exist.", navigation works
test("nothing is cut off or scrolls sideways", …)        // 320 and 360 px, and 360 px with text at 200%
test("touch targets measure at least 44 by 44 pixels", …) // every link and control, except links inside a sentence
```

`privacy.spec.ts` now opens every entry of `screens`, not only the first page.

- [ ] **Step 2: See them fail.**
- [ ] **Step 3: Implement** with `history.pushState` and the `popstate` event.
- [ ] **Step 4: See everything pass** with `cargo xtask check`; the checks of Task 1 now cover six screens.
- [ ] **Step 5: Commit** `feat(web): add navigation between areas`

### Task 3: Display switch (OpenSpec 3.3)

**Files:**
- Create: `web/public/display.js`, `web/src/{display.ts,device.ts}`, `web/e2e/display.spec.ts`
- Modify: `web/index.html`, `web/src/{Shell.tsx,shell.css,texts.ts}`, `web/src/screens/Household.tsx`, `web/biome.json` if needed

**Interfaces:**
- Produces:
  - `type Display = "dark" | "light" | "device"`; `useDisplay(): [Display, (display: Display) => void]`
  - `keep(name: string, value: string | null): void` and `kept(name: string): string | null`, which never throw. Names on the device start with `ritournelle.`
  - `data-display="dark"` or `"light"` on the root, absent for "Same as device"

The header has one button, named "Switch to whiteboard" or "Switch to blackboard". Household has a section "Display" with "Blackboard", "Whiteboard" and "Same as device".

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

### Task 4: Install and open without waiting (OpenSpec 3.4)

**Files:**
- Create: `web/public/app.webmanifest`, `web/public/icons/*.png`, `web/scripts/icons.ts`, `web/src/{service-worker.ts,offline.ts}`, `web/e2e/{offline.spec.ts,builds.ts}`
- Modify: `web/index.html`, `web/vite.config.ts`, `web/src/main.tsx`, `web/playwright.config.ts`, `web/package.json`, `.dockerignore`, `docs/hosting.md`

**Interfaces:**
- Produces: `/service-worker.js` with the list of files and a version made from their content; `/app.webmanifest`

Manifest: `name` and `short_name` "Ritournelle", `id`, `start_url` and `scope` "/", `display` "standalone", both colours `#222a28`, icons of 192 and 512 pixels, and a 512 one with `purpose` "maskable". `index.html` names a 180-pixel icon for Apple devices. The PNG files are drawn from `web/icon.svg` by `npm run icons` and are part of the repository.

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

### Task 5: Messages and plain pages (OpenSpec 3.5)

**Files:**
- Create: `web/src/screens/{About,ServerKnows}.tsx`, `web/src/{Messages.tsx,source.ts}`, `web/e2e/{messages,pages}.spec.ts`
- Modify: `web/src/{Shell.tsx,screens.tsx,texts.ts,shell.css}`, `web/src/screens/Household.tsx`, `web/e2e/core.spec.ts`, `web/playwright.config.ts`, `Cargo.toml`, `Cargo.lock`, `CONTRIBUTING.md`, `openspec/changes/add-app-foundation/tasks.md`

**Interfaces:**
- Consumes: `keep`, `kept`, `screens`, `loadCore`
- Produces: addresses `/about` and `/server-knows`, both linked from Household; `sourceOf(version: string): string`

**Texts**

HTTP warning, on every screen, when the browser does not consider the page secure:

> This address is not protected by HTTPS. Passkeys, notifications and offline use will not work. The person who runs this server can turn HTTPS on.

iPhone and iPad hint, when Apple's browser says that the app is not installed (`navigator.standalone === false`):

> Keep Ritournelle at hand: open the Share menu, then choose "Add to Home Screen".

About: the version; "Ritournelle is free software under the GNU Affero General Public License, version 3."; a link "Source code of this version"; a link to "What this server knows".

What this server knows, true for this version:

> **What it can read**
> - The network address, browser and language of each device, while it answers that device. It writes none of this down.
> - The day it was set up.
>
> **What it cannot read**
> - Anything about your household. This version has no accounts, and nothing you enter leaves this device.
> - Your display choice, which stays on this device.
>
> **What optional features change**
> - There are none yet.
>
> A hosting company or a proxy in front of the server also sees the network addresses.

- [ ] **Step 1: Write the failing tests**

```ts
test("the app warns when it is reached without HTTPS", …)
// Chrome sends http://ritournelle.test:4179 to this machine: the three features are named;
// closing hides it on every screen; opening the app again shows it
test("no warning on localhost", …)
test("an iPhone shows how to install, until told not to", …)   // still closed after reopening
test("an installed app and other browsers show no hint", …)    // standalone true, and absent
test("a message covers neither the screen nor the navigation", …) // 360 px, both messages at once
test("About shows version, licence and the matching source", …)
// 0.1.0-dev leads to …/ritournelle/tree/main, 0.1.0 to …/ritournelle/tree/v0.1.0
test("About still shows licence and source when the shared rules fail", …)
test("What this server knows opens from its address, without an account", …)
```

- [ ] **Step 2: See them fail.**
- [ ] **Step 3: Implement.** `source.ts` holds the address of the repository. `CONTRIBUTING.md` tells people who offer a changed version to put their own there, as the licence asks.
- [ ] **Step 4: Verify each statement** of "What this server knows" against a real data folder, a backup and a log at the level `trace`. Put what was looked at in the report.
- [ ] **Step 5: See everything pass** with `cargo xtask check`, and tick group 3 in `tasks.md`.
- [ ] **Step 6: Commit** `feat(web): add messages, About and server page`

---

## After the last task

The whole branch gets one review. Then the owner tries it on a real iPhone and Android phone over HTTPS, which no automated test here replaces: installing, the icon, the navigation above the phone's own bar, and opening in flight mode.
