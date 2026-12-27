# Host Ritournelle yourself

<!-- .github/workflows/checks.yml runs some of these commands word for word. -->

Ritournelle is young. Today it shows one page with its version, and nothing more: there are no accounts and no chores yet. Installing it is only useful for trying it.

This guide is for a home server, a NAS or a small rented server, and for someone who has used Docker once. Type each command in a terminal on that machine, in the folder `ritournelle`.

Ritournelle will need HTTPS, the encrypted form of web addresses (`https://`), for passkeys, for notifications and for use without a connection.

## What you need

- A machine with a 64-bit Intel, AMD or ARM processor.
- Docker Engine 25 or later, with Docker Compose.
- Git 2.41 or later. The repository uses a newer format (SHA-256), which older versions cannot read.
- An internet connection to build the program.
- About 128 MB of free memory to make or open a backup that has a passphrase.
- For the installation below: a domain name, such as `chores.example.org`, that leads to your machine, with ports 80 and 443 open to the internet and not used by another program. If you do not have this, read [Without a public address](#without-a-public-address) or [Behind a proxy you already have](#behind-a-proxy-you-already-have) first.

## Install

Get the files:

    git clone https://github.com/VKrebs/ritournelle

Go into the folder:

    cd ritournelle

Make your settings file:

    cp .env.example .env

Open `.env` in a text editor and write your address after `DOMAIN=`, without `https://`. It is the only setting that you must give.

Build and start. The first time takes several minutes:

    docker compose up --detach --build --wait

Then open `https://` followed by your address in a browser. You see the name Ritournelle and a version number.

Two programs now run. `ritournelle` holds your data. `caddy` is a proxy: it stands in front, adds HTTPS, and passes requests on. It gets a certificate, the proof of your address that HTTPS needs, and this can take a minute.

**Your address becomes publicly known.** For a public address, Caddy asks a public certificate authority, and every certificate they issue is written into public lists (certificate transparency). Anyone can read your name there. To avoid this, use a private network tool, or a wildcard certificate (one for `*.example.org`, which does not show the name `chores`) obtained by DNS validation.

To see whether both programs run:

    docker compose ps

To stop them, keeping your data:

    docker compose stop

To start them again:

    docker compose up --detach --wait

## Without a public address

A home connection often cannot receive visitors from the internet. You have three choices.

**Try it on the machine itself.** Write `DOMAIN=localhost` in `.env` and open `https://localhost` on that machine. Caddy makes a certificate of its own, so the browser warns you.

**A private network tool.** Such a tool connects your devices to each other, and nobody else. If yours can give your machine an HTTPS address, follow [Behind a proxy you already have](#behind-a-proxy-you-already-have) and let the tool be that proxy.

**Your own domain with DNS validation.** The certificate authority then checks a record of your domain, instead of visiting your machine. The Caddy of this setup cannot do that as it is: it needs an add-on made for the company that manages your domain. Use a proxy that can, or build Caddy with that add-on, following Caddy's documentation.

## Behind a proxy you already have

Your proxy must reach port 8080 of Ritournelle, and Caddy must not start. Make a file named `compose.override.yaml` next to `compose.yaml`, with this in it:

    services:
      ritournelle:
        ports:
          - "127.0.0.1:8080:8080"
      caddy:
        profiles: [unused]

Docker Compose reads this file by itself. All the commands of this guide then work as written, without Caddy. `.env` must still give `DOMAIN`.

`127.0.0.1` lets only programs on the same machine reach the port. If your proxy runs elsewhere, another machine or another container, change this so that it can reach the port. Port 8080 speaks plain HTTP: never open it to the internet.

Set up your proxy like this:

- It serves HTTPS.
- It gives Ritournelle an address of its own, not a folder such as `/chores` of another site.
- It closes an idle connection to Ritournelle after less than 10 seconds. Ritournelle closes it at 10 seconds, and a proxy that still uses it then shows errors.
- If you want the same privacy as with Caddy here, it keeps no access log, the list of who asked for what.

## Back up

The backup holds your data in one file. First protect it: open `.env`, remove the `#` before `RITOURNELLE_BACKUP_PASSPHRASE`, and write a passphrase between the single quotes. Choose several words, since a short passphrase can be guessed. Do not use the character `'` in it.

**If you lose the passphrase, nobody can open your backups. Nobody can help.** Keep it somewhere else than the backups.

Without a passphrase, the backup is not protected: anyone who gets the file can read the data.

After any change to `.env`, apply it. Without this step, the program keeps the old settings:

    docker compose up --detach --wait

Make the backup. The server can keep running:

    docker compose exec -T ritournelle ritournelle backup - > home.backup

It worked only if you read `The backup is complete`. If you also read `It is not protected`, the passphrase was not used.

Give every backup a new name, such as `home-2027-03-01.backup`: the `>` replaces a file that has the same name, even when the backup then fails. Copy the file away from this machine.

On Windows, PowerShell can damage the file, so use this instead:

    cmd /c "docker compose exec -T ritournelle ritournelle backup - > home.backup"

If the server is stopped, `exec` does not work. Use this:

    docker compose run --rm -T ritournelle backup - > home.backup

Backups with a passphrase are in the age format, so other age programs can open them too.

## Restore

The server must be stopped:

    docker compose stop ritournelle

If the backup has a passphrase, `.env` must give that same passphrase.

On a new installation where the server never started, run:

    docker compose run --rm -T ritournelle restore - < home.backup

If there is already data, which is the case once the server has started, run this instead. `--replace` first saves a copy of the data that is there:

    docker compose run --rm -T ritournelle restore --replace - < home.backup

PowerShell has no `<`, so on Windows use one of these:

    cmd /c "docker compose run --rm -T ritournelle restore - < home.backup"

    cmd /c "docker compose run --rm -T ritournelle restore --replace - < home.backup"

When you read `The data is restored`, start the server:

    docker compose up --detach --wait

The message also names `ritournelle serve`: with Docker, the command above does that. In the same way, where a message says `ritournelle restore`, type `docker compose run --rm -T ritournelle restore`.

To check, open `https://` followed by your address and `/api/health`. It shows `{"status":"ok"}`.

An older version of Ritournelle does not open data of a newer one.

`--replace` leaves a file named `before-restore-…` with the data that was there. If that data was damaged, its files are kept as they were, with `-damaged` in their names. A damaged copy cannot be restored as it is; keep it if someone may try to recover something from it.

### Move to another machine

Install there, copy your backup and your `.env` into the folder `ritournelle`, and restore.

### Delete all data

This cannot be undone. It also deletes the `before-…` copies, but not your backup files. Stop and remove the programs:

    docker compose down

Then delete the data:

    docker volume rm ritournelle_data

The data is in a volume, a storage space that Docker manages. Its name starts with the name of the folder. If you renamed the folder, find the name with `docker volume ls`, and use it wherever this guide says `ritournelle_data`.

## Upgrade

Make a [backup](#back-up) first. Then note the version that you have, in case you want to go back:

    git rev-parse --short HEAD

Get the new files:

    git pull

Get the newest Caddy (not needed behind your own proxy):

    docker compose pull caddy

Build and start:

    docker compose up --detach --build --wait

When a new version changes the form of the data, the server first saves a copy named `before-upgrade-…`, then upgrades. If the upgrade fails, the data stays as it was. This shows what happened:

    docker compose logs ritournelle

### Go back

Stop the server:

    docker compose stop ritournelle

Return to the version that you noted, written here as `VERSION`:

    git checkout VERSION

Build it:

    docker compose build

If the log named a `before-upgrade-…` copy and the upgrade succeeded, put that copy back, with its real name. What was entered after the upgrade is then no longer in the data, only in the `before-restore-…` copy that this makes:

    docker compose run --rm -T ritournelle restore --replace /data/before-upgrade-NAME.sqlite

Start:

    docker compose up --detach --wait

To upgrade again later, first run `git checkout main`.

### Remove old copies

Ritournelle never deletes the `before-upgrade-…` and `before-restore-…` copies. They are not protected by your passphrase, and they use disk space.

The `ritournelle` image holds only the program, with no tool to list or delete files. Borrow the tools of the Caddy image. This lists what is in the data volume:

    docker run --rm --volume ritournelle_data:/copies caddy:2.11-alpine ls -l /copies

This deletes one copy. Replace `NAME` to give the exact name from the list:

    docker run --rm --volume ritournelle_data:/copies caddy:2.11-alpine rm /copies/NAME

Delete only files that start with `before-`. The files that start with `ritournelle.` belong to the data in use.

## Settings

Settings are lines in `.env`. After a change, run `docker compose up --detach --wait`.

| Setting | What it does | Default |
|---|---|---|
| `DOMAIN` | The address where people reach your server | none, you must give it |
| `RITOURNELLE_BACKUP_PASSPHRASE` | Protects backups and opens them | none: backups are not protected |
| `RITOURNELLE_LOG` | How much the server writes in its log: `error`, `warn`, `info`, `debug`, `trace` or `off` | `info` |

Two more settings exist in the program: `RITOURNELLE_DATA`, the folder of the data, set to `/data` by the image, and `RITOURNELLE_LISTEN`, the address and port that the server answers on, set to `0.0.0.0:8080` (every address of the container) by the image. With Docker Compose, leave them as they are; lines for them in `.env` have no effect.

## The log

The log is what the server writes about its own work. Read it with:

    docker compose logs ritournelle

It holds starts and stops, upgrades, errors, requests that failed on the server's side, and the place in the code if the program crashes. Times are in UTC.

It never holds the network addresses of visitors, names, user names, what a request contains, or secrets from links.

To see every request while you look for a problem, write `RITOURNELLE_LOG=debug` in `.env` and apply it. Each request then appears as its kind (such as `GET`), the part of the server that it reached, the result and the time taken, still without names or addresses.

Two warnings:

- Naming a library in the setting, such as `info,hyper=trace`, can write what requests contain. Do this only if you accept that.
- `off` hides crashes too.

## What the server does not do

- It sends no usage data.
- Ritournelle makes no connection to other computers. Caddy, in front of it, contacts certificate authorities to get your certificate, and building the program downloads its parts from the internet.
- Its log holds no names and no addresses of visitors.
- Caddy keeps no access log here, and is set to leave out the errors that would show a visitor's address.
- The page loads nothing from other sites.
