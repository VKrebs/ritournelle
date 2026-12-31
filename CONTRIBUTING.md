# Contributing to Ritournelle

Do you want to translate Ritournelle, or correct a translation? You do not need to program: go to [How to add a language](#how-to-add-a-language) or [How to correct a text](#how-to-correct-a-text).

## What goes where

| Folder | Holds | Never holds |
|---|---|---|
| `crates/core` | Domain rules and encryption. Compiled into the server and, as WebAssembly, for the browser, which applies the household rules | Input or output, a clock, its own randomness |
| `crates/server` | The `ritournelle` program: HTTP, storage (all queries in one module), sign-in, notifications | A household rule of its own: it cannot read household content, and asks `crates/core` who may do what |
| `web` | The interface, in TypeScript and React | A domain rule, files loaded from another site |
| [`openspec`](openspec) | What to build: proposals, requirements, designs and tasks | Code, implementation plans |

The build commands are in `xtask`. They are written in Rust, so that they work on Windows, macOS and Linux.

## Set up

Install:

- Git.
- Rust, through [rustup](https://rustup.rs). `rust-toolchain.toml` then picks the exact version and the browser target by itself.
- A C linker, which Rust needs: `gcc` on Linux, the Xcode command line tools on macOS, the Visual Studio Build Tools on Windows.
- [Node.js](https://nodejs.org) 22.18 or later. It comes with `npm`.

Then, in the folder of your copy of the repository, install `wasm-bindgen`:

    cargo install --locked wasm-bindgen-cli --version 0.2.131

Its version must be the one of `wasm-bindgen` in `Cargo.lock`. If that version changes, the build stops and prints the right command.

## Build and check

Build first. This also installs the packages of `web` and generates the package that the web page imports. The web scripts (`npm --prefix web run …`) fail without it.

    cargo xtask build

Then `target/release/ritournelle serve` runs the server on http://127.0.0.1:8080, with its data in the folder `data`. The web page is carried inside the program, so build again after changing it.

The checks include browser tests, which run against that program and need Chromium. Download it once, after the first build:

    cd web
    npx playwright install chromium
    cd ..

On Linux, if the browser then lacks system libraries, add `--with-deps` to the `npx` command. To use an installed Chrome instead, skip the download and set the environment variable `CHROME_PATH` to the Chrome program file.

Run every check that a pull request must pass:

    cargo xtask check

It ends with `All checks passed`. To fix the formatting:

    cargo fmt
    npm --prefix web run format

## How a change is made

Every change goes through a pull request; `main` accepts nothing else. The steps are in [How a change is built](README.md#how-a-change-is-built).

Tests come first: write a test, see it fail, then write the code. The exceptions are configuration and purely visual styling. They get automated checks instead.

Commits follow [Conventional Commits](https://www.conventionalcommits.org) in their short form: one line such as `fix(web): catch errors when calling rules`, without a body or footer. The title of a pull request has the same form, because it becomes the commit on `main`.

Until the first release, the version in `Cargo.toml` ends in `-dev`, so that **About** links to the source on `main` and not to a tag that does not exist yet. The release step removes `-dev`.

## How to add a text

1. Add it to every file in `web/src/languages` under the same name, grouped by place, such as `today.empty`: `en.json`, `fr.json` and any language added since. If you do not speak one of them, ask for its text in the pull request. The checks fail until every file has it.
2. In the component, take `const text = useText();` and write `{text("today.empty")}`.

A text is in the [ICU message format](https://unicode-org.github.io/icu/userguide/format_parse/messages/). `{name}` is a value given by the code: `text("today.hello", { name })`. A count needs each plural form that the language uses:

    "{count, plural, one {# chore} other {# chores}}"
    "{count, plural, one {# tâche} other {# tâches}}"

In `fr.json`, the space inside « » and before `:` is `\u00a0`, and before `;`, `!` and `?` it is `\u202f`, written like that so that it can be seen: a line does not break there, and the checks refuse an ordinary space.

What the app says when something fails is in one table, `web/src/failures.ts`, with a text for each `Failure` of `web/src/keeper/messages.ts`. TypeScript refuses a failure without one.

What people wrote themselves, such as the name of a household, is in no language file. Its element is marked with `data-written`, and a member's name with `data-member` too, which may be handwritten. A code or a command that nobody may translate has `translate="no"`.

The name of the product, "Ritournelle", is not translated: it is `productName` in `web/src/product.ts`.

`useText()` gives a `Text`, not just a string. A component whose property people read or hear asks for that type, as in `label: Text`, so that a plain string cannot be passed to it. A component that looks the text up itself asks for its name, a `TextName`, as in `<Page title="today.title">`.

`npm --prefix web run lint` refuses a language that lacks a text, a value or a plural, writes a value in another form than English does, or has a broken text. In `.tsx` files it refuses words written between tags and in attributes such as `aria-label`, `title` or `label`. It does not follow a text kept in a variable or passed to a function: the type `Text` is for that. It also refuses a date or a number formatted outside `web/src/formats.ts`: in a text, write `{day, date, short}` or `{amount, number}`; elsewhere, use `useFormats()`.

## How to add a language

This part is for someone who speaks the language. You do not need to program or to install anything. You need a free [GitHub](https://github.com) account, and you do everything on GitHub's website.

What to expect:

- There are about 170 texts, most of them one or two sentences, some 2000 words in all.
- Other people read your translation before it is accepted. They may ask for changes.
- Only languages written from left to right can be added for now. The checks refuse a language written from right to left, such as Arabic or Hebrew: the screens cannot show it yet.

### 1. Make your file

1. Find the short code of your language: `es` for Spanish, `de` for German, `it` for Italian, `pl` for Polish. Your file is named after it, such as `es.json`. If [the folder of languages](web/src/languages) has that file already, your language is there.
2. Open [`en.json`](web/src/languages/en.json), the English texts. Click the button **Copy raw file** (two small squares, above the text). It copies the whole file.
3. Go to [the folder of languages](web/src/languages). Click **Add file**, then **Create new file**. If GitHub asks you to **fork** the project (make your own copy of it), accept.
4. Type the name of your file, such as `es.json`, and paste into the large box.

### 2. Translate

Each line has a name, a colon, and a text:

    "today.empty": "No chores yet.",

Translate only the text, on the right of the colon:

    "today.empty": "Todavía no hay tareas.",

The name on the left says where the text is shown. Keep it as it is. Keep the quotation marks around each text, the commas at the ends of the lines, and the spaces at their starts. The last line has no comma.

Inside a text, do not type `"`: it would end the text. Use the quotation marks of your language, such as `«»` or `“”`. Where the English has `\"Add to Home Screen\"`, write the words that an iPhone in your language shows, in your quotation marks.

For an apostrophe, always use `’` (you can copy it from here), not `'`. A straight `'` before `{` or `#` is read as a command: the app then shows `{name}` or `#` itself, not what it stands for.

#### Words between `{` and `}`

The app puts something there. `{name}` becomes "Ritournelle", and `{version}` a number. Keep these as they are, in English. You may move them to where your sentence needs them.

    "version.number": "Version {version}",
    "version.number": "Versión {version}",

A part with `date`, `time` or `number` is a code too, such as `{today, date, ::EEEEdMMMM}`. It means: today's day of the week, day and month. The app writes them in your language, in the order of each person's country. Do not translate or change anything in it: the checks refuse a changed one. The text `header.today` is only such a code, so leave that line as it is.

In `formats.example`, translate only the words between the codes. A code can give the name of a day, such as "lunes". If your language changes the ending of such a word inside a sentence, write the sentence so that the name stands after a colon.

#### Texts with a number

Some texts change with a number. Such a text has several forms:

    "{count, plural, =0 {Personalise} one {Personalise (# change)} other {Personalise (# changes)}}"

- `count, plural` stays as it is.
- Each form is a word, such as `one` or `other`, then its text between `{` and `}`. Translate only that text. Keep the words `=0`, `one` and `other`.
- `=0` is the text for exactly zero.
- `#` becomes the number. Keep it. Only a form for one single number may say it in words instead, such as `=1 {one chore}`.

Languages need different forms. Spanish needs the same as English. Polish needs `one`, `few`, `many` and `other`:

    "{count, plural, =0 {Dostosuj} one {Dostosuj (# zmiana)} few {Dostosuj (# zmiany)} many {Dostosuj (# zmian)} other {Dostosuj (# zmiany)}}"

Always keep `other`. If your language needs more forms, the checks name the missing ones: add them in the same way.

In `fr.json` you see `\u00a0` and `\u202f`. They are special spaces that French needs. Other languages do not write them.

#### How Ritournelle speaks

- Plain, everyday words and short sentences.
- Polite, and never blaming: "No chores yet.", not "You have not added any chores."
- A **household** is the people who share a home. Each is a **member**; a **manager** is a member who runs the household. A **chore** is a task at home. **Effort points** will say how much work a chore is. **Blackboard** and **whiteboard** are the dark and the light look.
- The five words `today.title`, `calendar.title`, `history.title`, `chores.title` and `household.title` stand side by side at the bottom of a phone. Choose short ones.

Does your language have a familiar and a polite way to say "you"? French uses the polite "vous". If you are not sure which fits yours, ask in your pull request.

### 3. Send it

1. Click **Commit changes…** (this saves your file). As the message, write `feat(web): add Spanish`, with the name of your language. Leave the longer description empty. Click **Propose changes**.
2. Click **Create pull request**. A pull request asks the project to take your file. Keep the same words as its title, and click **Create pull request** again if GitHub shows it.

### 4. Read the checks

A program now checks your file. Its result is near the bottom of your pull request's page. It takes some minutes. The first time, it may wait until someone of the project lets it start.

A red cross means that something is to be fixed. Click **Details** beside the check named **checks**, and look for the name of your file. For example:

    es.json lacks today.empty

The line `today.empty` is missing from your file. Add it, with its text.

    pl.json: formats.personalise lacks the plural form "few" of {count}

The text `formats.personalise` needs a form `few`.

Other messages:

- `es.json: notice.iphone takes no value, but en.json takes {name}`: `{name}` is missing or was changed, or a straight `'` stands before it.
- `es.json: formats.example lacks {amount, number}` and `es.json: formats.example has {amount}, which en.json does not have`: a code was changed. Write it as the first message shows it.
- `es.json: formats.personalise lacks # in the form "other" of {count}, so the number is not shown`: put `#` back into the text of the form `other`.
- `ar.json: Arabic is written from right to left, which the app cannot show yet`: this language cannot be added for now.
- ``expected `,` or `}` at line 4 column 3`` under `Build failed`: a quotation mark or a comma is missing or extra in your file, at that line or just before it.
- `File content differs from formatting output`: the layout differs from the English file. Start each line that has a text with two spaces, and end the file with an empty line.

To fix your file, open the tab **Files changed** of your pull request, click **…** at the top of your file, then **Edit file**. Save with **Commit changes…**. The checks run again. Fix one thing at a time: a new run may show the next one.

### 5. See it in the app

Only someone who builds the program can look at your translation in the app. In your pull request, you can ask for pictures of it.

### For programmers: add a country

The countries to choose from are in [`web/src/regions.json`](web/src/regions.json), one line each:

    "CH": { "languages": ["de", "fr", "it"], "firstDay": 1 },

The name is the country's two-letter code. `languages` lists the languages spoken there that browsers can format, the most used first: the first one writes the digits when the app's language is not among them. `firstDay` is the day that weeks start on, from 1 for Monday to 7 for Sunday. A country with no such language has an empty list and `writesLike`, a locale that writes as it does. The browser names the country, so no translation changes.

`web/e2e/formats.spec.ts` compares each `firstDay` with the browser's own data, and checks that the browser can format each locale.

A date written in words follows the country's order only if the app's language writes it that way somewhere, so that nobody reads "lundi décembre 28". The rule is `wordsLocale` in [`web/src/formats.ts`](web/src/formats.ts).

## How to correct a text

This too needs only a free [GitHub](https://github.com) account.

1. Open the file of the language in [the folder of languages](web/src/languages), such as [`fr.json`](web/src/languages/fr.json).
2. Click the pencil above the text (**Edit this file**). If GitHub asks you to **fork** the project (make your own copy of it), accept.
3. Correct the text, on the right of the colon. The rules are in [Translate](#2-translate).
4. Click **Commit changes…**. As the message, write what you did, such as `fix(web): correct a French text`. If the reason is not plain to see, say it in the pull request.
5. Go on as in [Send it](#3-send-it), from **Propose changes**, and [Read the checks](#4-read-the-checks).

## Where to change a look

| To change | Edit, under `web/src` |
|---|---|
| A colour, typeface, text size, weight, line height, spacing, radius or width, everywhere | `styles/tokens.css` |
| What a plain element looks like, such as a heading or the focus outline | `styles/base.css` |
| One component or screen | The `.module.css` file beside it |
| The icon | `../icon.svg`, then `npm --prefix web run icons`, and commit the pictures that it draws |

A colour is written `light-dark(whiteboard, blackboard)`. The names in a module are its own: the build makes them unique, so a change there stays there.

Some changes are not in one place:

- **A typeface:** its package in `web/package.json`, then in `tokens.css` its `@import` and `--font-hand` or `--font-text`.
- **A typeface, text size, weight or heading's line height:** `web/e2e/look.spec.ts` repeats them on purpose, so that a change of look is meant. Change it too.
- **The colour of a board,** `--board`: `web/public/display.js` repeats both, for the browser's own bar before the styles load. `web/e2e/display.spec.ts` repeats them too. The blackboard's is also in `web/public/app.webmanifest`, `web/icon.svg` and `web/e2e/offline.spec.ts`.
- **The width of phones,** 720 px: media queries cannot read a variable. It is in `tokens.css`, in every module that has a `@media`, in `web/scripts/style-rules.ts` and in `web/e2e/look.spec.ts`.
- **The height under which the navigation of a phone no longer stays on the screen,** 400 px: in `styles/base.css`, `shell/Navigation.module.css`, `web/scripts/style-rules.ts` and `web/e2e/areas.spec.ts`.

A value that only the code knows, such as a member's colour or the width of a band, is handed to the style as a variable: `style={{ "--member": colour }}`. Give it a default in `tokens.css`, which lists every variable.

`npm --prefix web run lint` refuses, with the file and the line:

- in a module or in `base.css`, a literal colour, size, weight, typeface, spacing or radius, and a variable that `tokens.css` does not have. `0`, `none`, `inherit`, `transparent` and `currentColor` are fine, and so is `%` for a width or a height. A new value gets a variable in `tokens.css`, and only there;
- in a module, a rule that reaches other components: every selector starts with a class, or `&`, and has no element, `*`, `#id` or `:global`;
- `left` and `right`: write `start` and `end`;
- `!important`, `@value`, `@scope`, shadows and `font-variation-settings`;
- words in `content`, which nobody translates: only `""` and `none`;
- `outline: none` or `0`, and the browser's own widths and colours, such as `thin` or `CanvasText`, in borders, outlines and underlines;
- `composes … from` another file;
- in a `.tsx` file, a `style` attribute that sets anything but variables;
- a style file that is not a module, other than `tokens.css` and `base.css`;
- a screen width other than `(width < 720px)` for phones and `(width >= 720px)` for the rest;
- a screen height other than `(height < 400px)`.

The browser tests in `web/e2e/look.spec.ts` check every screen on both displays: typefaces, sizes, contrast and accessibility. The handwriting is for headings and members' names. The one exception is the name of the product in the header, marked with `data-product-name`.

## How to add a component

A building block used by several screens goes in `web/src/parts`: `Name.tsx`, with `Name.module.css` beside it.

    import styles from "./Name.module.css";

Then `className={styles.title}` uses the class `.title` of that file. A property that people read or hear is a `Text` or a `TextName`, as in [How to add a text](#how-to-add-a-text). `Page`, `Button`, `Link`, `StandaloneLink`, `Notice`, `Offer` (a sentence with its button), `Form`, `Field` and `PasswordField` are there already. A `Link` leads to an address of the app; a link that stands alone, not in a sentence, is a `StandaloneLink`, also to another site.

## How to add a screen

1. Add its title to the language files.
2. Write `web/src/screens/Name.tsx`, which draws a `<Page title="…">`, with a module beside it only if it needs a look of its own.
3. Add its address and title to `web/src/screen-list.ts`, with `area: true` to put it in the navigation, or `open: true` if people may see it who are not signed in, then its component to `web/src/screens.ts`.

The look checks read that list, so the new screen is checked without anything else to do.

`web/e2e/founding.setup.ts` founds one household for each run, as a password takes a second, and the servers of the tests have copies of it. The browser tests start signed in to it, on a server that they share, through the `test` of `web/e2e/signed-in.ts`. A test that signs in or out, or changes what the server says, takes the one of `web/e2e/households.ts`, which has a server of its own, with that household (`server`) or new (`newServer`). A test of a failure that no honest server gives puts its answers in the place of the keeper: `web/e2e/fake-keeper.ts`.

## The keeper

`web/src/keeper` runs beside the page, in a web worker. It alone has the keys, calls the shared rules, asks the server about the household and stores what the device keeps. The page hands it what someone typed, and gets names, settings and one word for what went wrong. The one secret that it gives to the page is the recovery code, to be shown once.

- A screen asks `web/src/session.ts` who is signed in, or `web/src/first-start.ts` for the first start. It never asks the server about a household, nor the storage for keys.
- **A new step** goes into `Steps` in `messages.ts` and into `worker.ts`. What it gives to the page is no secret.
- **What changes who is signed in, or what is kept,** runs in `alone`, so that two tabs do not do it at once.
- **Keys are deleted only when someone signs out, signs in anew or sets up a new household, or when our server says that the session is over.** A server that cannot be reached, fails or lost its data is no reason.
- **An answer that the server did not give before** gets its meaning in `meanings` in `server.ts`.

`web/e2e/keeper-page` is a page that the tests use to reach the keeper without a screen. `cargo xtask check` builds it, and looks that nothing of it is in the app.

## The list of common passwords

`web/src/common-passwords.txt` holds passwords that the app refuses, whatever their length. `node web/scripts/common-passwords.ts` writes it from one state of [SecLists](https://github.com/danielmiessler/SecLists), named in the script. Its first lines are the licence, which has to stay. The other rules for a password are in `web/src/passwords.ts`.

## The service worker

`web/src/service-worker.ts` keeps the page on the devices. A browser that has it looks for a newer one at the same address, `/service-worker.js`, so this address must never change or disappear: a device would keep the old worker, and its old copy of the app. To remove the worker, ship one at that address which takes over at once, deletes the caches and unregisters itself.

A device keeps each file with the headers that it came with, so the page keeps its security policy. A change of the policy reaches devices only with a new version of the page: a release that changes the server alone does not reach them.

## Who checks what

What a household writes is sealed on a member's device. The server keeps it without being able to read it, and the devices do not believe the server. So each side checks, both with the code of `crates/core`. The messages between them are in `wire.rs`.

| | The server checks | The devices check |
|---|---|---|
| The signed list of members | Each new change: its signatures, its author's rights, that it follows the last one, that its sender is its author, that a new invitation ends within 7 days, that no more than 200 get each new key, and how fast the list grows (`LIMITS`) | All of it, from the founding on, each time, and that it goes on from the list they knew. If it does not, a person has to say yes to this one list, while signing in. A new device: that it has the last entry which the known one knew |
| Household keys | That a new key comes with one lock for each member with a login and each open invitation, and with older keys, all of the right length. No lock is kept for an invitation that has expired | That a lock, or an older key, gives the key which the list announces. They use every one that does, lock a new key to no invitation that has expired, and seal older keys again where someone sealed a false one (`Opened::mend`) |
| Sealed records | Whose record it is, that the sender may write there, its version, its key number and its length | Who signed each part inside, that they were allowed to write it, and that they saw the same list. That none is missing, or older than the one that this device saw last, or another one in its place (`Seen` in `device.rs`) |
| A new household | The setup code (`first_start.rs`), and that the founding, both first records and both locks have the right form (`SetUp::check`). Never the password: it does not get it | That the password is long and hard to guess (`web/src/passwords.ts`) |

- **The signed list alone decides who may do what.** The tables `member` and `invitation` follow it and are never asked about a right.
- **A change of the list is made in one place,** `Submitted::make` in `making.rs`, with the new household key, the locks and the record that it needs. The devices in the server's tests use it too.
- **A change that closes something is never refused for a limit:** a removal, a cancelled invitation, a role taken away. `counted` in `roster/entry.rs` says which changes are counted: renewals of keys for their author alone, so that nobody keeps another from shutting out a lost device, and the rest for the household.
- **An address for members stands in `ADDRESSES`** in `crates/server/src/api.rs`. Add its lines to `places` in `crates/server/src/api/tests.rs`: the isolation test then gives it every identifier of another household, in the path and in the body.
- **An address for anyone stands in `OPEN_ADDRESSES`** in the same file, and in the list of the test `every_address_is_for_members_or_open_on_purpose`. The whole internet can use it: it takes little, does little, and answers the same whether or not someone exists.
- **A device uses nothing that the server gives before `Everything::open` has checked it.** What is wrong is refused or left out, even if the server accepted it.

## Rules of the project

- **Texts only in translation files.** Every text that people see or hear from a screen reader is there, in every language file, never in the code. [How to add a text](#how-to-add-a-text).
- **Tell the truth on "What this server knows".** A change that lets the server or another company learn something new updates the page "What this server knows" in the same change. Its sentences are listed in `web/src/screens/ServerKnows.tsx`, one text name each. `web/e2e/server-knows.spec.ts` says what backs each of them. It fails when a table gets a column that no sentence tells of: then change the page first, not only the test.
- **Keep the promises of [`docs/security.md`](docs/security.md) true.** A change that touches one, a limit, a setting or the name of a test on that page changes the page too, in the same change. Report a weakness as [SECURITY.md](SECURITY.md) says, never in a public issue.
- **Never edit a released data upgrade.** Servers have already run it. Add a new upgrade instead.
