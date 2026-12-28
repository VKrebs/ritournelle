# Design

## Context

There is no existing code. The app must run on a small rented server or a home server/NAS, work offline on phones, and later grow into a public service. See proposal.md for motivation.

## Goals / Non-Goals

**Goals:**
- One container and one data folder for self-hosters
- One implementation of every domain rule, usable on the server and offline
- A language can be added by contributing a translation file

**Non-Goals:**
- Running several server instances side by side
- Native mobile apps

## Decisions

### Names
The crates are `ritournelle-core` and `ritournelle-server`, the image is `ritournelle`, and settings start with `RITOURNELLE_`.

### Workspace layout
- `crates/core`: domain rules and encryption, no input/output. Compiles natively and to WebAssembly.
- `crates/server`: HTTP, storage, sign-in, notifications.
- `web/`: TypeScript interface.

### Domain rules in one Rust crate, shared through WebAssembly
Household content is encrypted on the devices (see `add-households`), so the browser computes due dates, balances, suggestions and permissions. The server never does. The rules and the encryption still live in Rust: every device must get exactly the same result, the format of encrypted changes is shared with the server, and millions of random cases can be tested quickly outside a browser.
- *Alternative:* write the rules in TypeScript. Possible since the server does not need them, but the encryption format would then exist twice, and number and date handling is easier to get subtly wrong.

### SQLite, behind one storage layer
One file in the data folder keeps hosting and backup simple. All queries stay in one module of `crates/server`, so a later move to PostgreSQL for a public service stays contained.
- *Alternative:* PostgreSQL now. Rejected: a second component for every self-hoster, for a benefit that arrives only with the public service.

### Installable web app
A self-hosted server can send web notifications with its own keys. Native apps would tie every self-hoster to push credentials held by one publisher.

### Interface libraries
Axum for HTTP, React with Vite for the interface, ICU message format for translations. These are common choices with many contributors. Check that each library is still maintained before adding it.

### Visual style: blackboard with a ribbon
Chosen with the household after comparing several drawings and a clickable prototype.
- **Surface:** a plain board, dark or light. No cards, shadows or decoration. Thin lines separate things.
- **Type:** Caveat for headings and names, Inter for everything else, in two weights. Four sizes: 48 px (40 px on phones), 30, 18 and 15. Both typefaces are served by the app itself, never from another site.
- **Colour:** each member has one chalk colour, used for their name, strikes, band and markers. Nothing else is coloured, except lateness.
- **Signature elements:** a finished chore is struck out in the member's colour; the band of past effort runs into the line of rare chores ahead.

These values are design tokens defined once. The palette holds six member colours; from the seventh member on, colours repeat, and names always accompany them.

### Styles are easy to find and to change
Values such as colours, sizes and spacing live in one file of design tokens. Everything else about a component's look lives in a style file of its own, beside it, whose names cannot reach another component. Automated checks refuse a literal value outside the tokens and a rule that reaches beyond its component. So a new look is mostly a change of one file, and a change to one component cannot break another.
- *Alternative:* utility classes in the markup. Rejected: the look would be spread over every screen.

### Texts live in translation files from the first screen
One file per language holds every visible text, by name. Program code contains only names, and automated checks refuse anything else. Styles use directions such as "start" and "end" instead of "left" and "right", so that right-to-left languages stay possible.

### Tests come first
The code is written test-first: a failing test for each scenario, then the least code that passes it, then tidying up. Rules and encryption are tested in Rust, screens in a real browser against the real server. Configuration and purely visual styling get automated checks (contrast, typefaces, sizes) instead of a test beforehand.
- *Alternative:* write the tests after the code. Rejected: a test that never failed proves little, and mistakes in encryption or balances are hard to see.

### HTTPS is handled in front of the app
The Docker example includes a reverse proxy that obtains certificates. Passkeys, notifications and offline use all require HTTPS.

### Content security policy
The server sends a policy that allows only its own files and connections. This enforces the privacy requirement and limits the damage of an injected script, which matters because the keys live in the browser.

### Backups
A backup is a consistent copy made by SQLite itself. With a passphrase set, it is encrypted in the age format, which other tools can open too.

## Risks / Trade-offs

- [WebAssembly slows the first load] → Set a size budget for the module, compress it and cache it after the first visit
- [Two languages raise the bar for contributors] → Keep rules in `core`, screens in `web`, and document which change goes where
- [Homes without a public address cannot get certificates easily] → Document the options, including a domain with DNS validation and a private network tool
- [SQLite limits concurrent writes] → Households are small; measure in change 3 with 50 simulated households
