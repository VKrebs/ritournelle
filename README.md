# Ritournelle

Ritournelle is a household chores tracker that keeps rare chores from being forgotten, shares effort fairly and visibly, and keeps a history of what was done. What a household writes is encrypted on its devices, so that the server cannot read it. Open source (AGPL-3.0), self-hosted. It is in English and French, and [other languages are welcome](CONTRIBUTING.md#how-to-add-a-language).

This folder holds the agreed requirements in [OpenSpec](https://github.com/Fission-AI/OpenSpec) format. There are no chore features yet. You can set up a household, sign in to it with a password on any device, and sign out. The app also has its areas, settings for the language, for dates and numbers and for the display, and pages about itself and what the server knows. The server keeps a data folder that it can back up and restore. [CONTRIBUTING.md](CONTRIBUTING.md) says how to build and check it.

**Use it for a trial only.** You cannot invite anyone yet, and whoever forgets the password has lost the household: the recovery code cannot be used yet.

To try it on your own machine with Docker, follow the [hosting guide](docs/hosting.md): installation, HTTPS, the first start, backups and upgrades.

[What Ritournelle protects, and what it does not](docs/security.md) says how far you can trust the encryption, and what is not built yet. To report a weakness privately, see [SECURITY.md](SECURITY.md).

## Build order

Each change builds on the ones before it. Changes 1 and 2 together make the first version worth installing: an app that people can sign in to. Apply and archive them in this order.

| Order | Change | What people can do once it is built |
|---|---|---|
| 1 | `add-app-foundation` | Host the app and open it in English or French |
| 2 | `add-households` | Sign in, invite members, set roles and manage their account |
| 3 | `add-offline-sync` | Read and edit without a connection |
| 4 | `add-chores` | Create chores, see what is due, log completions in one tap |
| 5 | `add-fair-sharing` | See each member's balance and get fair suggestions |
| 6 | `add-history-and-calendar` | Browse the past, and see the month ahead |
| 7 | `add-reminders` | Get one daily summary and, for those who want it, a calendar feed |
| Later | `add-server-administration` | Host several separate households on one server |

## How a change is built

`main` only changes through pull requests that pass the checks (the rules are in `.github/main-ruleset.json`).

OpenSpec says what to build. [Superpowers](https://github.com/obra/superpowers) guides how. When they disagree, the specs win.

Changes are large, so each numbered group of tasks in `tasks.md` gets its own plan, branch and pull request.

1. **Start** a branch named after the change and the group, such as `add-app-foundation-1`.
2. **Plan** with the Superpowers skill `writing-plans`, from the change's specs, design and tasks. The plan goes to `docs/superpowers/plans/` and points to tasks by number instead of repeating requirements.
3. **Build test-first** with `test-driven-development`: one failing test per scenario, then the least code that passes it, then tidying up. Each commit holds a test and its code, and is [named by convention](CONTRIBUTING.md#how-a-change-is-made).
4. **Learn something new?** Correct the spec first, in the same branch, then the code.
5. **Review** with `requesting-code-review` and `verification-before-completion`, tick the tasks that were really verified, and open a pull request.
6. **Archive** the change with `openspec archive <change>` once all its groups are accepted. Its requirements move to `openspec/specs/`, which always describes the app as built.

Useful commands:

    npm install -g @fission-ai/openspec
    openspec list                      # the changes and their progress
    openspec show add-app-foundation   # one change
    openspec validate --all --strict

## Name

A *ritournelle* is a refrain that keeps coming back, as chores do. The name is written the same way in every language. Before the first public release, check that the web address and the trademark are free (INPI, EUIPO).

## Not in version 1

- Several households on one server (specified in `add-server-administration`, to build after change 7)
- Public sign-up and hosting as a service (planned for later; households are kept apart from the start so it stays possible)
- Separate rules for adults and children
- Automatic translation of chore names that people type
- Right-to-left languages
- Streaks, badges and rewards
- Apps from the app stores; the web app is installed from the browser
- Syncing directly between devices without the server (discussed; see the design of `add-offline-sync`)
- Skipping or postponing a single occurrence
- Email of any kind
