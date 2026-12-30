//! The `backup` and `restore` commands of the real program.

mod common;

use std::process::{Output, Stdio};

use common::{Server, program, wait};

const SETTING: &str = "RITOURNELLE_BACKUP_PASSPHRASE";

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn the_program_backs_up_through_a_pipe() {
    let folder = tempfile::tempdir().unwrap();
    let server = Server::start(folder.path());
    let elsewhere = tempfile::tempdir().unwrap();
    let new = elsewhere.path().join("data");

    let mut backup = program()
        .args(["backup", "-", "--data"])
        .arg(folder.path())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let restore = program()
        .args(["restore", "-", "--data"])
        .arg(&new)
        .stdin(backup.stdout.take().unwrap())
        .output()
        .unwrap();
    assert!(wait(&mut backup).success());
    let backup: Output = backup.wait_with_output().unwrap();

    let said = text(&backup.stderr);
    assert!(said.contains("not protected"), "{said}");
    assert!(said.contains(SETTING), "{said}");
    assert!(restore.status.success(), "{restore:?}");
    assert!(restore.stdout.is_empty(), "{restore:?}");
    let said = text(&restore.stderr);
    assert!(said.contains("ritournelle serve"), "{said}");
    assert!(said.contains("has to sign in again"), "{said}");
    assert_eq!(Server::start(&new).get("/api/health").0, 200);
    drop(server);
}

#[test]
fn the_program_writes_and_reads_a_named_file() {
    let folder = tempfile::tempdir().unwrap();
    Server::start(folder.path()).stop();
    let elsewhere = tempfile::tempdir().unwrap();
    let file = elsewhere.path().join("home.backup");

    let backup = program()
        .arg("backup")
        .arg(&file)
        .env("RITOURNELLE_DATA", folder.path())
        .output()
        .unwrap();
    assert!(backup.status.success(), "{backup:?}");
    let restore = program()
        .args(["restore", "--replace"])
        .arg(&file)
        .env("RITOURNELLE_DATA", folder.path())
        .output()
        .unwrap();

    assert!(restore.status.success(), "{restore:?}");
    let said = text(&restore.stderr);
    assert!(said.contains("before-restore-"), "{said}");
}

#[test]
fn an_empty_passphrase_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    Server::start(folder.path()).stop();

    for command in ["backup", "restore"] {
        let output = program()
            .args([command, "-", "--data"])
            .arg(folder.path())
            .env(SETTING, "")
            .stdin(Stdio::null())
            .output()
            .unwrap();

        assert!(!output.status.success(), "{output:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
        let said = text(&output.stderr);
        assert!(said.contains(SETTING) && said.contains("empty"), "{said}");
    }
}

#[test]
fn the_passphrase_is_neither_an_option_nor_in_the_help() {
    for command in ["backup", "restore"] {
        let help = program()
            .args([command, "--help"])
            .env(SETTING, "s3cret-passphrase")
            .output()
            .unwrap();

        let help = text(&help.stdout);
        assert!(help.contains(SETTING), "{help}");
        assert!(!help.contains("s3cret"), "{help}");
        assert!(!help.contains("--passphrase"), "{help}");
    }
}
