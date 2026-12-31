# Host Ritournelle yourself

<!-- .github/workflows/checks.yml runs some of these commands word for word. -->

Ritournelle is young. You can set up a household and sign in to it, but there are no chores yet, and you cannot invite anyone. Installing it is only useful for trying it.

**Use it for a trial only: whoever forgets the password has lost the household.** The recovery code that you get cannot be used yet, and nobody can reset a password. Both come with later versions. [What Ritournelle protects, and what it does not](security.md) lists the other limits.

This guide is for a home server, a NAS or a small rented server, and for someone who has used Docker once. Type each command in a terminal on that machine. The installation makes a folder `ritournelle`; type all later commands in it. On Linux or a NAS, if Docker answers `permission denied`, put `sudo` before `docker`, or add your user to the group `docker` (which gives that user full control of the machine).

Ritournelle needs HTTPS, the encrypted form of web addresses (`https://`): without it, nobody can sign in, except in a browser on the machine itself. It will also need it for passkeys, for notifications and for use without a connection.

## What you need

- A machine with a 64-bit Intel, AMD or ARM processor.
- Docker Engine 25 or later, with Docker Compose.
- Git 2.41 or later. The repository uses a newer format (SHA-256), which older versions cannot read.
- An internet connection to build the program.
- Memory and disk space to build it. In a trial of the build steps outside Docker, they used up to about 1 GB of memory by themselves, so a small server with 1 GB may not manage it. Disk space was not measured: allow several GB. Images to download, with nothing to build, will come later.
- About 128 MB of free memory to make or open a backup that has a passphrase.
- For the installation below: a domain name, such as `chores.example.org`, that leads to your machine, with ports 80 and 443 open to the internet and not used by another program. If you do not have this, read [Without a public address](#without-a-public-address) or [Behind a proxy you already have](#behind-a-proxy-you-already-have) first.

## Install

Get the files:

    git clone https://github.com/VKrebs/ritournelle

Go into the folder:

    cd ritournelle

Make your settings file. Do this only if there is no `.env` yet: the command replaces the file, and with it the passphrase in it.

    cp .env.example .env

On Linux or a NAS, let Caddy read its settings file: it cannot when your account keeps new files to itself.

    chmod 644 Caddyfile

### Before you choose the address

**With the steps below, your address becomes publicly known, for good.** As soon as Caddy starts, it asks a public certificate authority for a certificate, the proof of your address that HTTPS needs. Every such certificate is written into public lists (certificate transparency), where anyone can read the name.

To avoid this, do not continue here:

- Use a private network tool: see [Without a public address](#without-a-public-address).
- Or use a wildcard certificate (one for `*.example.org`, which does not show the name `chores`). This setup cannot get one. You need a proxy that can: see [Behind a proxy you already have](#behind-a-proxy-you-already-have).

### Start

Open `.env` in a text editor and write your address after `DOMAIN=`, without `https://`. It is the only setting that you must give.

Build and start. The first time takes several minutes:

    docker compose up --detach --build --wait

Then open `https://` followed by your address in a browser. You see the name Ritournelle and a field for a setup code: see [Set up your household](#set-up-your-household). The certificate can take a minute.

If the command ends with an error, these show what happened:

    docker compose logs ritournelle
    docker compose logs caddy

If Caddy says `permission denied` for the `Caddyfile`, run `chmod 644 Caddyfile`, then `docker compose stop caddy`, and start again.

Two programs now run. `ritournelle` holds your data. `caddy` is a proxy: it stands in front, adds HTTPS, and passes requests on.

To see whether both programs run:

    docker compose ps

To stop them, keeping your data:

    docker compose stop

To start them again:

    docker compose up --detach --wait

### Set up your household

A new server asks for a setup code, so that nobody else who finds your address can set it up before you. The server writes the code in its log. Read it with:

    docker compose logs --no-log-prefix ritournelle

Look for these lines, where four groups of four letters and digits stand in the place of `XXXX-XXXX-XXXX-XXXX`:

    This server is new. To set it up, open its address in a browser and enter this code:
        XXXX-XXXX-XXXX-XXXX

If there are several, the server was started several times: only the last code works. Do not show the log to anyone before you are done.

**If you cannot find the code,** start the server again. It then writes a new one, which you read with the same command as above:

    docker compose restart ritournelle

Enter the code in the browser. Then:

1. Name your household, and give your own name in it. The server cannot read these names.
2. Choose a user name, which the server can read, and a password of at least 16 characters. Four or five words that have nothing to do with each other are easy to remember. Do not use a password that you have elsewhere: Ritournelle does not check yet whether it was leaked.
3. Write down the recovery code that you are shown, and type its last 4 characters.

You are the first manager of the household, and the setup code stops working. On any other device, open the same address and sign in with your user name and your password.

**If you are asked to sign in, although you never set up this server,** somebody else was first: they had your code. Nothing of yours is there yet, so [delete all data](#delete-all-data) and start the server again:

    docker compose up --detach --wait

Then use the new code, and show it to nobody.

**Without the password, nobody can open the household in this version, not even you with full control of the machine.** Keep the recovery code all the same: a later version opens the household with it. If you forgot the password and a device is still signed in, do not sign out there. If none is, only a new start is left: [delete all data](#delete-all-data).

If you run the program without Docker, with `ritournelle serve`, the code appears in the terminal where it runs. `RITOURNELLE_LOG` does not change that, here or with Docker.

### Install it on your devices

Ritournelle can be installed like an app, from the browser, once you have opened your address with HTTPS:

- **Android,** in Chrome: the menu ⋮, then **Install app** or **Add to Home screen**.
- **iPhone and iPad,** in Safari: the Share button, then **Add to Home Screen**.
- **Windows,** in Edge or Chrome: the install icon in the address bar, or the browser's menu.
- **macOS:** in Safari, **File**, then **Add to Dock**. In Chrome or Edge, the install icon in the address bar.

Once opened, it is kept on the device, so that it opens at once, also when the server does not answer. Without HTTPS, or with a certificate that the browser warns about, it is not kept.

## Without a public address

A home connection often cannot receive visitors from the internet. You have three choices.

**Try it on the machine itself.** Follow [Install](#install) with `DOMAIN=localhost`, and open `https://localhost`. This works only in a browser on that same machine, so not for a NAS or server without a screen. Caddy makes a certificate of its own, so the browser warns you. The setup code is where [Set up your household](#set-up-your-household) says.

**A private network tool.** Such a tool connects your devices to each other, and nobody else. If yours can give your machine an HTTPS address, follow [Behind a proxy you already have](#behind-a-proxy-you-already-have) and let the tool be that proxy.

**Your own domain with DNS validation.** The certificate authority then checks a record of your domain, instead of visiting your machine. The Caddy of this setup cannot do that. Use a proxy that can, as described next.

## Behind a proxy you already have

Here your proxy adds HTTPS, and Caddy must not start. If you already started Caddy, first remove the running programs. Your data stays:

    docker compose down

**1. Get the files,** if you do not have them yet:

    git clone https://github.com/VKrebs/ritournelle

Go into the folder:

    cd ritournelle

Make your settings file. Do this only if there is no `.env` yet: the command replaces the file, and with it the passphrase in it.

    cp .env.example .env

In `.env`, write the address that your proxy serves after `DOMAIN=`. Only Caddy uses it, but Docker Compose asks for it.

**2. Say where your proxy is.** Make a file named `compose.override.yaml` next to `compose.yaml`. Docker Compose reads it by itself. For a proxy that runs on this same machine, outside Docker, write this in it:

    services:
      ritournelle:
        ports:
          - "127.0.0.1:8080:8080"
      caddy:
        profiles: [unused]

For a proxy on another machine, replace `127.0.0.1` with the address of this machine on your home network, such as `192.168.1.10`. Never write `"8080:8080"` alone: that opens the port on every network of the machine, and ports published by Docker usually pass by its firewall. Port 8080 speaks plain HTTP, without encryption: never open it to the internet.

For a proxy in another container on this machine, publish no port. Put both on one Docker network instead, with this in the file. Replace `proxy` with the name of your proxy's network, which `docker network ls` shows:

    services:
      ritournelle:
        networks: [default, proxy]
      caddy:
        profiles: [unused]
    networks:
      proxy:
        external: true

**3. Start:**

    docker compose up --detach --build --wait

**4. Set up your proxy.** It passes requests to `127.0.0.1:8080`, to port 8080 of the home network address, or to `ritournelle:8080` for a proxy in a container. Then open `https://` followed by your address, and [set up your household](#set-up-your-household).

- It serves HTTPS.
- It does not ask for a login of its own in front of the app: that is not supported yet.
- It gives Ritournelle an address of its own, not a folder such as `/chores` of another site.
- It gives Ritournelle a host name of its own. The same name with another port is not enough: browsers would give the other program the session of whoever is signed in here.
- It passes on the headers of each request as they came, `Host` too. If the app says that the server does not take requests from this address, look here first.
- It does not change the pages and files on the way, for example by adding a script or by rewriting them. If it does, devices do not keep the app, and it does not open without your server.
- It closes an idle connection to Ritournelle after less than 10 seconds. Ritournelle closes it at 10 seconds, and a proxy that still uses it then shows errors.
- If you want the same privacy as with Caddy here, it keeps no access log, the list of who asked for what.

All the other commands of this guide work as written, without Caddy.

## Back up

The backup holds your data in one file. First protect it: open `.env`, remove the `#` before `RITOURNELLE_BACKUP_PASSPHRASE`, and write a passphrase between the single quotes. Choose several words, since a short passphrase can be guessed. Do not use the character `'` in it.

**If you lose the passphrase, nobody can open your backups. Nobody can help.** Keep a copy of it away from this machine: if the machine dies, `.env` is lost with it. Do not keep that copy together with the backups.

Without a passphrase, the backup is not protected: whoever gets the file knows what the server knows, such as the user names, and can try to guess the passwords. The names that your household wrote stay unreadable without a password.

On Linux or a NAS, other users of the machine may be able to read `.env`, and the passphrase in it. Keep it to yourself:

    chmod 600 .env

After any change to `.env`, apply it. Without this step, the program keeps the old settings:

    docker compose up --detach --wait

**On Windows,** PowerShell has no `<`, and may change what passes through `>`: an old version ruins a backup while the program reports success. So each command here with `>` or `<` is followed by the one to use on Windows instead.

Make the backup. The server can keep running:

    docker compose exec -T ritournelle ritournelle backup - > home.backup

On Windows:

    cmd /c "docker compose exec -T ritournelle ritournelle backup - > home.backup"

It worked only if you read `The backup is complete`. If you also read `It is not protected`, the passphrase was not used.

Other users of the machine may be able to read the backup file too. On Linux or a NAS, close it in the same way, with `chmod 600 home.backup`.

Give every backup a new name, such as `home-2027-03-01.backup`: the `>` replaces a file that has the same name, even when the backup then fails. Copy the file away from this machine.

If the server is stopped, `exec` does not work. Use this:

    docker compose run --rm -T ritournelle backup - > home.backup

On Windows:

    cmd /c "docker compose run --rm -T ritournelle backup - > home.backup"

Backups with a passphrase are in the age format, so other age programs can open them too.

## Restore

The server must be stopped:

    docker compose stop ritournelle

If the backup has a passphrase, `.env` must give that same passphrase.

On a new installation where the server never started, run:

    docker compose run --rm -T ritournelle restore - < home.backup

On Windows:

    cmd /c "docker compose run --rm -T ritournelle restore - < home.backup"

If there is already data, which is the case once the server has started, run this instead. `--replace` first saves a copy of the data that is there:

    docker compose run --rm -T ritournelle restore --replace - < home.backup

On Windows:

    cmd /c "docker compose run --rm -T ritournelle restore --replace - < home.backup"

When you read `The data is restored`, start the server:

    docker compose up --detach --wait

After every restore, everyone has to sign in again, with the user name and password that they had when the backup was made. A server with a restored household asks for no setup code.

A restored backup undoes what happened since. If the list of members has changed since the backup, the app says so when someone signs in, and asks whether to go on with the older list. Tell the others that you restored a backup, but not through the app, so that they know what to answer. Whoever was removed since then is a member again.

**If a device is lost,** restoring also signs it out: make a backup, and restore it at once with `--replace`. This version has no other way.

**If the app says that this server holds no household any more,** or a server that you had set up asks for a setup code, it started without its data. Do not set it up again, and let nobody sign out: that would delete what opens the household on their devices. Look for the data first. It is in the volume `ritournelle_data`, which this lists:

    docker volume ls

To check, open `https://` followed by your address and `/api/health`. It shows `{"status":"ok"}`.

An older version of Ritournelle does not open data of a newer one.

`--replace` leaves a file named `before-restore-…` with the data that was there. If you restored the wrong backup, see [Safety copies](#safety-copies).

### Move to another machine

Install there, copy your backup and your `.env` into the folder `ritournelle`, and restore.

### Delete all data

This cannot be undone. It also deletes the `before-…` copies, but not your backup files. Stop and remove the programs:

    docker compose down

Then delete the data:

    docker volume rm ritournelle_data

## Upgrade

Make a [backup](#back-up) first. Then note the version that you have, in case you want to go back:

    git rev-parse --short HEAD

Get the new files:

    git pull

On Linux or a NAS, let Caddy read its settings file again, as a changed file may be closed to it:

    chmod 644 Caddyfile

Get the newest Caddy (not needed behind your own proxy):

    docker compose pull caddy

Build and start:

    docker compose up --detach --build --wait

A device that has used Ritournelle before shows the new version from the second time it is opened: the first time, it shows the version that it kept, and fetches the new one. An installed app must be closed completely, not only left, and opened again.

When a new version changes the form of the data, the server first saves a copy named `before-upgrade-…`, then upgrades. If the upgrade fails, the data stays as it was. These show what happened, also when the start fails for another reason:

    docker compose logs ritournelle
    docker compose logs caddy

Each build leaves the old image and the layers that it was built from on the disk. To free that space, you can run these two commands. Each asks before it removes anything, and neither touches your data.

This removes every image that has lost its name to a newer one and that no container uses, also those of other projects on this machine:

    docker image prune

This removes the build cache that is not in use, also that of other projects. The next build then takes as long as the first:

    docker builder prune

### Go back

Stop the server:

    docker compose stop ritournelle

Return to the version that you noted, written here as `VERSION`:

    git checkout VERSION

Build it:

    docker compose build

If the upgrade succeeded and made a `before-upgrade-…` copy, put that copy back. The log names it, and so does the [list of copies](#safety-copies). Write its name in place of `FILE`. What was entered after the upgrade is then only in the `before-restore-…` copy that this makes:

    docker compose run --rm -T ritournelle restore --replace /data/FILE

Start:

    docker compose up --detach --wait

To upgrade again later, first run `git checkout main`.

## Safety copies

The server saves `before-upgrade-…` before it changes the form of the data, and `restore --replace` saves `before-restore-…`. Ritournelle never deletes them. They are not protected by your passphrase, and they use disk space.

They are in Docker's storage, not in the folder `ritournelle`. List them, with their sizes and dates:

    docker compose exec ritournelle ritournelle copies

If the server is stopped, use this:

    docker compose run --rm ritournelle copies

In the commands below, `FILE` stands for a whole name from that list, such as `before-restore-20270301T101500.000Z.sqlite`.

### Get back what a restore replaced

Stop the server:

    docker compose stop ritournelle

Put back the copy that the restore named:

    docker compose run --rm -T ritournelle restore --replace /data/FILE

Start:

    docker compose up --detach --wait

This also saves what it replaces, as a new `before-restore-…` copy, so nothing is lost. A copy with `-damaged` in its name cannot be restored as it is; keep it if someone may try to recover something from it.

### Take a copy out, or delete it

To get a copy into the folder where you are, once the server has been started:

    docker compose cp ritournelle:/data/FILE .

A copy with `-damaged` in its name can be several files, and recent data can be in any of them. The command that lists the copies also names each of these files. Run the command once for each of them, with its name as `FILE`, before you delete the copy. Sometimes none of them has exactly the name of the copy, only that name with an ending such as `-wal`.

To delete a copy:

    docker compose exec ritournelle ritournelle copies delete FILE

If the server is stopped, replace `exec ritournelle ritournelle` with `run --rm ritournelle`.

## Settings

Settings are lines in `.env`. After a change, run `docker compose up --detach --wait`.

| Setting | What it does | Default |
|---|---|---|
| `DOMAIN` | The address where people reach your server | none, you must give it |
| `RITOURNELLE_BACKUP_PASSPHRASE` | Protects backups and opens them | none: backups are not protected |
| `RITOURNELLE_LOG` | How much the server writes in its log: `error`, `warn`, `info`, `debug`, `trace` or `off` | `info` |
| `RITOURNELLE_SOURCE` | The address of the source code, which **About** links to. It starts with `https://` or `http://` | the project's own |

Two more settings exist in the program: `RITOURNELLE_DATA`, the folder of the data, set to `/data` by the image, and `RITOURNELLE_LISTEN`, the address and port that the server answers on, set to `0.0.0.0:8080` (every address of the container) by the image. With Docker Compose, leave them as they are; lines for them in `.env` have no effect.

### If you changed Ritournelle

Ritournelle is under the GNU Affero General Public License, version 3. If you offer a changed version to others over a network, the licence asks you to offer them its source code. Publish it, and set `RITOURNELLE_SOURCE` in `.env` to its address, so that **About** links to yours.

## The log

The log is what the server writes about its own work. Read it with:

    docker compose logs ritournelle

It holds starts and stops, upgrades, errors, requests that failed on the server's side, and the place in the code if the program crashes. Times are in UTC. Until your household is set up, each start also writes a [setup code](#set-up-your-household), whatever `RITOURNELLE_LOG` says.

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
- Neither program may change files outside its data or gain rights over the system, and each may use at most 512 MB of memory and 200 processes. Where a NAS warns that it cannot apply a limit, that limit does not apply there; that is all that happens.
