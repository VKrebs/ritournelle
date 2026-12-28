//! The `copies` command of the real program, and messages that name commands.

// A panic fails the test. Clippy sees this only in the test functions themselves.
#![allow(clippy::unwrap_used)]

mod common;

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use common::{Server, program};

const DATABASE: &str = "ritournelle.sqlite";
const UPGRADE: &str = "before-upgrade-1-20261227T101500.000Z.sqlite";
const RESTORE: &str = "before-restore-20261228T062351.297Z.sqlite";
const DAMAGED: &str = "before-restore-20261226T080000.000Z-damaged.sqlite";

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn copies(folder: &Path, arguments: &[&str]) -> Output {
    program()
        .arg("copies")
        .args(arguments)
        .env("RITOURNELLE_DATA", folder)
        .output()
        .unwrap()
}

/// The names in the list, in its order.
fn listed(output: &Output) -> Vec<String> {
    assert!(output.status.success(), "{output:?}");
    text(&output.stdout)
        .lines()
        .map(|line| line.split_whitespace().next().unwrap().to_owned())
        .collect()
}

fn write(folder: &Path, name: &str, size: usize) {
    fs::write(folder.join(name), vec![0; size]).unwrap();
}

/// Every file and folder with its content, to show that nothing changed.
fn everything(folder: &Path) -> Vec<(String, Vec<u8>)> {
    let mut all: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            let name = entry.file_name().into_string().unwrap();
            (name, fs::read(entry.path()).unwrap_or_default())
        })
        .collect();
    all.sort();
    all
}

#[test]
fn lists_copies_with_date_and_size_newest_first() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    write(folder, UPGRADE, 8192);
    write(folder, RESTORE, 2_500_000);
    for other in [
        DATABASE,
        "ritournelle.sqlite-wal",
        "ritournelle.lock",
        "backup-0123456789abcdef.partial",
        "before-restore-20261228T070000.000Z.sqlite.partial",
        // Only a damaged copy has files beside it.
        "before-restore-20261228T062351.297Z.sqlite-wal",
        "home.backup",
        "old.sqlite",
    ] {
        write(folder, other, 10);
    }
    fs::create_dir(folder.join("before-restore-20261229T000000.000Z.sqlite")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        DATABASE,
        folder.join("before-restore-20261230T000000.000Z.sqlite"),
    )
    .unwrap();

    let output = copies(folder, &[]);

    assert_eq!(listed(&output), [RESTORE, UPGRADE]);
    let list = text(&output.stdout);
    let lines: Vec<&str> = list.lines().collect();
    assert!(lines[0].contains("2.5 MB"), "{list}");
    assert!(lines[0].ends_with("2026-12-28 06:23 UTC"), "{list}");
    assert!(lines[1].contains("8 KB"), "{list}");
    assert!(lines[1].ends_with("2026-12-27 10:15 UTC"), "{list}");
    let said = text(&output.stderr);
    assert!(said.contains("passphrase does not protect"), "{said}");
    assert!(
        said.contains("`ritournelle copies delete <NAME>`"),
        "{said}"
    );
}

#[test]
fn a_damaged_copy_is_one_entry_with_its_files() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    write(folder, DAMAGED, 4000);
    for end in ["-wal", "-shm", "-journal"] {
        write(folder, &format!("{DAMAGED}{end}"), 1000);
    }
    write(folder, RESTORE, 100);
    // What a restore keeps of files left beside a database that was gone.
    let alone = "before-restore-20261225T080000.000Z-damaged.sqlite";
    write(folder, &format!("{alone}-wal"), 3000);

    let output = copies(folder, &[]);

    assert_eq!(listed(&output), [RESTORE, DAMAGED, alone]);
    let list = text(&output.stdout);
    assert!(list.lines().nth(1).unwrap().contains("7 KB"), "{list}");
    assert!(list.lines().nth(2).unwrap().contains("3 KB"), "{list}");

    let output = copies(folder, &["delete", DAMAGED, alone]);

    assert!(output.status.success(), "{output:?}");
    assert_eq!(everything(folder), [(RESTORE.to_owned(), vec![0; 100])]);
}

#[test]
fn copies_of_the_same_minute_are_listed_newest_first() {
    let folder = tempfile::tempdir().unwrap();
    let first = "before-restore-20261228T062310.000Z.sqlite";
    let second = "before-upgrade-1-20261228T062330.000Z.sqlite";
    let third = "before-restore-20261228T062350.500Z-damaged.sqlite";
    for name in [first, second, third] {
        write(folder.path(), name, 10);
    }

    let output = copies(folder.path(), &[]);

    assert_eq!(listed(&output), [third, second, first]);
}

/// What the owner needs to get all of a damaged copy: a command for each of its
/// files in Docker Compose, where they cannot be seen, and else their names.
fn assert_names_every_file(said: &str, files: &[String], compose: bool) {
    for file in files {
        let line = if compose {
            format!("\n    docker compose cp ritournelle:/data/{file} .\n")
        } else {
            format!("\n    {file}\n")
        };
        assert!(said.contains(&line), "{line:?}: {said}");
    }
    assert!(said.contains("any of them"), "{said}");
    assert_eq!(said.contains("docker"), compose, "{said}");
    assert_eq!(said.contains("server has been started"), compose, "{said}");
}

#[test]
fn every_file_of_a_damaged_copy_is_named() {
    let elsewhere = tempfile::tempdir().unwrap();
    let backup = elsewhere.path().join("home.backup");
    let source = tempfile::tempdir().unwrap();
    Server::start(source.path()).stop();
    let made = program()
        .arg("backup")
        .arg(&backup)
        .env("RITOURNELLE_DATA", source.path())
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");

    for compose in [false, true] {
        // A damaged database with its changes beside it, and changes alone.
        for database in [true, false] {
            let folder = tempfile::tempdir().unwrap();
            let folder = folder.path();
            if database {
                write(folder, DATABASE, 0);
                fs::write(folder.join(DATABASE), "SQLite").unwrap();
            }
            write(folder, "ritournelle.sqlite-wal", 100);
            let mut command = program();
            command
                .args(["restore", "--replace"])
                .arg(&backup)
                .env("RITOURNELLE_DATA", folder);

            let restored = said_by(command, compose);

            let mut files: Vec<String> = everything(folder)
                .into_iter()
                .map(|(name, _)| name)
                .filter(|name| name.starts_with("before-restore-"))
                .collect();
            files.sort();
            assert_eq!(files.len(), if database { 2 } else { 1 }, "{restored}");
            let copy = files[0].strip_suffix("-wal").unwrap_or(&files[0]);
            assert!(restored.contains(&format!("the copy {copy}")), "{restored}");
            assert_names_every_file(&restored, &files, compose);

            let mut command = program();
            command.arg("copies").env("RITOURNELLE_DATA", folder);
            if compose {
                command.env("RITOURNELLE_COMPOSE", "1");
            }
            let output = command.output().unwrap();
            assert_eq!(listed(&output), [copy]);
            assert_names_every_file(&text(&output.stderr), &files, compose);
        }
    }
}

#[test]
fn a_locked_folder_names_the_command_that_stops_the_server() {
    let folder = tempfile::tempdir().unwrap();
    let _server = Server::start(folder.path());

    for compose in [false, true] {
        let mut command = program();
        command
            .args(["restore", "--replace", "-"])
            .env("RITOURNELLE_DATA", folder.path())
            .stdin(std::process::Stdio::null());

        let said = said_by(command, compose);

        assert!(said.contains("Stop it first"), "{said}");
        let stop = "`docker compose stop ritournelle`";
        assert_eq!(said.contains(stop), compose, "{said}");
    }
}

#[test]
fn says_so_when_there_is_no_copy() {
    let folder = tempfile::tempdir().unwrap();
    write(folder.path(), DATABASE, 10);

    let output = copies(folder.path(), &[]);

    assert!(output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let said = text(&output.stderr);
    assert!(said.contains("There are no safety copies"), "{said}");
}

#[test]
fn a_missing_data_folder_is_an_error_and_is_not_created() {
    let folder = tempfile::tempdir().unwrap();
    let missing = folder.path().join("mistyped");

    for arguments in [&[][..], &["delete", RESTORE]] {
        let output = copies(&missing, arguments);

        assert!(!output.status.success(), "{output:?}");
        let said = text(&output.stderr);
        assert!(said.contains("There is no data folder"), "{said}");
        assert!(!missing.exists());
    }
}

#[test]
fn deletes_only_the_named_copy_while_the_server_runs() {
    let folder = tempfile::tempdir().unwrap();
    let server = Server::start(folder.path());
    let folder = folder.path();
    write(folder, UPGRADE, 10);
    write(folder, RESTORE, 10);
    let mut expected = everything(folder);
    expected.retain(|(name, _)| name != UPGRADE);

    // Also with --data after the names, as for the other commands.
    let output = program()
        .args(["copies", "delete", UPGRADE, "--data"])
        .arg(folder)
        .output()
        .unwrap();

    assert!(output.status.success(), "{output:?}");
    let said = text(&output.stderr);
    assert!(said.contains(&format!("Deleted {UPGRADE}")), "{said}");
    assert_eq!(everything(folder), expected);
    assert_eq!(server.get("/api/health").0, 200);
}

#[test]
fn refuses_everything_that_is_not_a_copy() {
    let outside = tempfile::tempdir().unwrap();
    let folder = outside.path().join("data");
    fs::create_dir(&folder).unwrap();
    write(outside.path(), "x", 10);
    write(outside.path(), RESTORE, 10);
    write(&folder, DATABASE, 10);
    write(&folder, "ritournelle.sqlite-wal", 10);
    write(&folder, UPGRADE, 10);
    write(&folder, DAMAGED, 10);
    write(&folder, &format!("{DAMAGED}-wal"), 10);
    fs::create_dir(folder.join("before-restore-20261229T000000.000Z.sqlite")).unwrap();
    fs::create_dir(folder.join("before-restore-x.sqlite")).unwrap();
    // Only Unix adds to it below.
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut wrong = vec![
        DATABASE.to_owned(),
        "ritournelle.sqlite-wal".to_owned(),
        "../x".to_owned(),
        format!("../{RESTORE}"),
        "/etc/hosts".to_owned(),
        format!("./{UPGRADE}"),
        folder.join(UPGRADE).to_str().unwrap().to_owned(),
        "before-restore-20261229T000000.000Z.sqlite".to_owned(),
        RESTORE.to_owned(),
        "before-restore-x.sqlite/../ritournelle.sqlite".to_owned(),
        format!("{DAMAGED}-wal"),
        ".".to_owned(),
        "..".to_owned(),
        String::new(),
    ];
    #[cfg(unix)]
    {
        let link = "before-restore-20261230T000000.000Z.sqlite";
        std::os::unix::fs::symlink(DATABASE, folder.join(link)).unwrap();
        // A plain name here, but a path on Windows.
        let backslash = "before-restore-..\\x.sqlite";
        write(&folder, backslash, 10);
        wrong.extend([link.to_owned(), backslash.to_owned()]);
    }
    let before = everything(&folder);

    for name in wrong {
        let output = copies(&folder, &["delete", &name]);

        assert!(!output.status.success(), "{name}: {output:?}");
        let said = text(&output.stderr);
        assert!(said.contains("Nothing was deleted"), "{name}: {said}");
        assert!(said.contains("before-upgrade-"), "{name}: {said}");
        assert!(said.contains("`ritournelle copies`"), "{name}: {said}");
        assert_eq!(everything(&folder), before, "{name}");
    }
    assert!(outside.path().join("x").exists());
    assert!(outside.path().join(RESTORE).exists());
}

#[test]
fn one_wrong_name_deletes_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    write(folder, UPGRADE, 10);
    write(folder, RESTORE, 10);
    let before = everything(folder);

    let output = copies(folder, &["delete", UPGRADE, DATABASE, RESTORE]);

    assert!(!output.status.success(), "{output:?}");
    let said = text(&output.stderr);
    assert!(said.contains("Nothing was deleted"), "{said}");
    assert_eq!(everything(folder), before);
}

/// Runs a command that names others in its messages.
fn said_by(mut command: Command, compose: bool) -> String {
    if compose {
        command.env("RITOURNELLE_COMPOSE", "1");
    }
    text(&command.output().unwrap().stderr)
}

#[test]
fn messages_name_docker_compose_commands_only_there() {
    let folder = tempfile::tempdir().unwrap();
    Server::start(folder.path()).stop();
    let elsewhere = tempfile::tempdir().unwrap();
    let file = elsewhere.path().join("home.backup");
    let run = |arguments: &[&str], data: &Path, compose| {
        let mut command = program();
        command.args(arguments).env("RITOURNELLE_DATA", data);
        said_by(command, compose)
    };
    let file = file.to_str().unwrap();
    run(&["backup", file], folder.path(), false);
    let restore = ["restore", "--replace", file];

    let said = run(&restore, folder.path(), true);
    for expected in [
        "`docker compose up --detach --wait`",
        "`docker compose cp ritournelle:/data/before-restore-",
        "`docker compose run --rm ritournelle copies`",
        "not in the current folder",
        "Once the server has been started",
    ] {
        assert!(said.contains(expected), "{expected}: {said}");
    }
    assert!(!said.contains("`ritournelle "), "{said}");

    let said = run(&restore, folder.path(), false);
    assert!(said.contains("`ritournelle serve`"), "{said}");
    assert!(
        said.contains("saved in the data folder as before-restore-"),
        "{said}"
    );
    assert!(!said.contains("docker"), "{said}");

    let said = run(&["health", "--listen", "127.0.0.1:1"], folder.path(), true);
    assert!(
        said.contains("`docker compose up --detach --wait`"),
        "{said}"
    );
    assert!(said.contains("`docker compose logs ritournelle`"), "{said}");
    assert!(!said.contains("`ritournelle "), "{said}");

    // A database that is cut off within its first bytes, and one that is
    // something else.
    for content in ["SQLite", "a letter"] {
        let damaged = tempfile::tempdir().unwrap();
        fs::write(damaged.path().join(DATABASE), content).unwrap();
        let command = if content == "SQLite" {
            &["serve", "--listen", "127.0.0.1:0"][..]
        } else {
            &["backup", "-"]
        };

        let said = run(command, damaged.path(), true);

        assert!(said.contains("`docker compose stop ritournelle`"), "{said}");
        let restore = "`docker compose run --rm -T ritournelle restore --replace - < <file>`";
        assert!(said.contains(restore), "{said}");
        let windows = "On Windows, use the form that docs/hosting.md gives.";
        assert!(said.contains(windows), "{said}");
        assert!(!said.contains("`ritournelle "), "{said}");
    }

    // Only 1 says so.
    let mut command = program();
    command
        .args(["health", "--listen", "127.0.0.1:1"])
        .env("RITOURNELLE_COMPOSE", "0");
    let said = said_by(command, false);
    assert!(said.contains("`ritournelle serve`"), "{said}");
}
