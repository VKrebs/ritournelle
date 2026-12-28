# Contributing to Ritournelle

## What goes where

| Folder | Holds | Never holds |
|---|---|---|
| `crates/core` | Domain rules and encryption. Compiled into the server and, as WebAssembly, for the browser, which applies the household rules | Input or output, a clock, its own randomness |
| `crates/server` | The `ritournelle` program: HTTP, storage (all queries in one module), sign-in, notifications | A household rule: it cannot read household content, so it has none to apply |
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

1. Add it to `web/src/languages/en.json` and `fr.json` under the same name, grouped by place, such as `today.empty`.
2. In the component, take `const text = useText();` and write `{text("today.empty")}`.

A text is in the [ICU message format](https://unicode-org.github.io/icu/userguide/format_parse/messages/). `{name}` is a value given by the code: `text("today.hello", { name })`. A count needs each plural form that the language uses:

    "{count, plural, one {# chore} other {# chores}}"
    "{count, plural, one {# tâche} other {# tâches}}"

In `fr.json`, the space inside « » and before `:` is `\u00a0`, and before `;`, `!` and `?` it is `\u202f`, written like that so that it can be seen: a line does not break there, and the checks refuse an ordinary space.

The name of the product, "Ritournelle", is not translated: it is `productName` in `web/src/product.ts`.

A new language is a new file in `web/src/languages`, named after its code, such as `es.json`, with every text of `en.json`. Its `language.name` is the name of the language in that language. No code changes.

`useText()` gives a `Text`, not just a string. A component whose property people read or hear asks for that type, as in `label: Text`, so that a plain string cannot be passed to it. A component that looks the text up itself asks for its name, a `TextName`, as in `<Page title="today.title">`.

`npm --prefix web run lint` refuses a language that lacks a text, a value or a plural, or has a broken text. In `.tsx` files it refuses words written between tags and in attributes such as `aria-label`, `title` or `label`. It does not follow a text kept in a variable or passed to a function: the type `Text` is for that.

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

Then `className={styles.title}` uses the class `.title` of that file. A property that people read or hear is a `Text` or a `TextName`, as in [How to add a text](#how-to-add-a-text). `Page`, `Button`, `Link`, `StandaloneLink` and `Notice` are there already. A `Link` leads to an address of the app; a link that stands alone, not in a sentence, is a `StandaloneLink`, also to another site.

## How to add a screen

1. Add its title to the language files.
2. Write `web/src/screens/Name.tsx`, which draws a `<Page title="…">`, with a module beside it only if it needs a look of its own.
3. Add its address and title to `web/src/screen-list.ts`, with `area: true` to put it in the navigation, then its component to `web/src/screens.ts`.

The look checks read that list, so the new screen is checked without anything else to do.

## The service worker

`web/src/service-worker.ts` keeps the page on the devices. A browser that has it looks for a newer one at the same address, `/service-worker.js`, so this address must never change or disappear: a device would keep the old worker, and its old copy of the app. To remove the worker, ship one at that address which takes over at once, deletes the caches and unregisters itself.

A device keeps each file with the headers that it came with, so the page keeps its security policy. A change of the policy reaches devices only with a new version of the page: a release that changes the server alone does not reach them.

## Rules of the project

- **Texts only in translation files.** Every text that people see or hear from a screen reader is there, in English and French, never in the code. [How to add a text](#how-to-add-a-text).
- **Tell the truth on "What this server knows".** A change that lets the server or another company learn something new updates the page "What this server knows" in the same change. Its sentences are listed in `web/src/screens/ServerKnows.tsx`, one text name each.
- **Never edit a released data upgrade.** Servers have already run it. Add a new upgrade instead.
