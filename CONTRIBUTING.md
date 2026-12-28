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

## How to add a text

1. Add it to `web/src/languages/en.json` and `fr.json` under the same name, grouped by place, such as `today.empty`.
2. In the component, take `const text = useText();` and write `{text("today.empty")}`.

A text is in the [ICU message format](https://unicode-org.github.io/icu/userguide/format_parse/messages/). `{name}` is a value given by the code: `text("today.hello", { name })`. A count needs each plural form that the language uses:

    "{count, plural, one {# chore} other {# chores}}"
    "{count, plural, one {# tâche} other {# tâches}}"

The name of the product, "Ritournelle", is not translated: it is `productName` in `web/src/product.ts`.

A new language is a new file in `web/src/languages`, named after its code, such as `es.json`, with every text of `en.json`. Its `language.name` is the name of the language in that language. No code changes.

`useText()` gives a `Text`, not just a string. A component whose property people read or hear asks for that type, as in `label: Text`, so that a plain string cannot be passed to it.

`npm --prefix web run lint` refuses a language that lacks a text, a value or a plural, or has a broken text. In `.tsx` files it refuses words written between tags and in attributes such as `aria-label`, `title` or `label`. It does not follow a text kept in a variable or passed to a function: the type `Text` is for that.

## Rules of the project

- **Texts only in translation files.** Every text that people see or hear from a screen reader is there, in English and French, never in the code. [How to add a text](#how-to-add-a-text).
- **Tell the truth on "What this server knows".** A change that lets the server or another company learn something new updates the page "What this server knows" in the same change. The page does not exist yet.
- **Never edit a released data upgrade.** Servers have already run it. Add a new upgrade instead.
