//! Making and restoring backups: a consistent copy of the database, protected
//! in the age format when there is a passphrase.

use std::fs::File;
use std::io::{self, ErrorKind, Read, Write};
use std::iter;
use std::path::Path;

use age::secrecy::SecretString;
use age::{DecryptError, Decryptor, Encryptor, scrypt};
use anyhow::{Context, Result, anyhow, ensure};

use crate::storage::{self, Flaw, Kind, Temporary, accounts};
use crate::{advice, copies};

/// The setting that holds the passphrase.
pub const PASSPHRASE: &str = "RITOURNELLE_BACKUP_PASSPHRASE";

/// How a file in the age format begins.
const PROTECTED: &[u8] = b"age-encryption.org/";

/// How much work, as a power of two, a passphrase costs to make a backup: 128
/// MiB of memory, the same on every machine. age would pick by the machine's
/// speed, and a fast one asks for 1 GiB.
const COST: u8 = 17;

/// The most that opening accepts: 256 MiB of memory. A container has 512, and
/// one that asks for more is killed without a word.
const MOST_COST: u8 = 18;

const DAMAGED: &str =
    "The backup is damaged or was cut off. Nothing was changed. Use another copy.";

/// Writes a backup of the data in the folder, which a server may be using.
pub fn create(folder: &Path, output: &mut impl Write, passphrase: Option<&str>) -> Result<()> {
    let database = storage::database_path(folder);
    // Nothing is created for a folder without data: its name may be mistyped.
    ensure!(
        database.is_file(),
        "There is no data in {}. Check --data or RITOURNELLE_DATA.",
        folder.display()
    );
    storage::remove_stale_temporaries(folder);
    // Before there is an unprotected copy: a machine that lacks the memory for
    // the passphrase ends the program without a chance to remove it.
    let protection = passphrase.map(protection).transpose()?;
    let copy = Temporary::new(folder, "backup").map_err(|error| not_backed_up(folder, error))?;
    storage::snapshot(&database, &copy)
        // What restore would refuse must not pass for a backup.
        .and_then(|()| storage::check_database(copy.path()))
        .map_err(|error| not_backed_up(folder, error))?;
    let mut source =
        File::open(copy.path()).map_err(|error| not_backed_up(folder, error.into()))?;
    send(&mut source, output, protection).context(
        "Could not write the backup, so it is not complete. Delete what was written, check the \
         free disk space, then try again.",
    )
}

/// Why no backup was made, and what to do about it.
fn not_backed_up(folder: &Path, error: anyhow::Error) -> anyhow::Error {
    let data = folder.display();
    let restore = advice::restore_over_the_data(advice::installation());
    // Without the cause where it would name the temporary file, now gone.
    match storage::flaw_in(&error) {
        Some(Flaw::Damaged) => anyhow!(
            "The data in {data} is damaged, so no backup was made. Keep your earlier backups. To \
             go back to one, {restore}."
        ),
        Some(Flaw::Newer) => anyhow!(
            "The data in {data} was written by a newer version of Ritournelle, so no backup was \
             made. Make the backup with that version, or a later one."
        ),
        Some(Flaw::Foreign) => anyhow!(
            "{} is not a Ritournelle database, so no backup was made. Check --data or \
             RITOURNELLE_DATA. If the folder is the right one, the data is damaged: keep your \
             earlier backups. To go back to one, {restore}.",
            storage::database_path(folder).display()
        ),
        Some(Flaw::InUse) => anyhow!(
            "Another program is using the data in {data}, so no backup was made. Stop that \
             program, then try again."
        ),
        None => error.context(format!(
            "Could not back up the data in {data}. Check the permissions of the folder and the \
             free disk space."
        )),
    }
}

/// What encrypts with the passphrase. Deriving its key takes the memory.
fn protection(passphrase: &str) -> Result<Encryptor> {
    let mut recipient = scrypt::Recipient::new(SecretString::from(passphrase.to_owned()));
    recipient.set_work_factor(COST);
    Encryptor::with_recipients(iter::once(&recipient as &dyn age::Recipient))
        .context("Could not protect the backup with the passphrase.")
}

fn send(
    source: &mut File,
    output: &mut impl Write,
    protection: Option<Encryptor>,
) -> io::Result<()> {
    match protection {
        None => {
            io::copy(source, output)?;
        }
        Some(protection) => {
            let mut protected = protection.wrap_output(&mut *output)?;
            io::copy(source, &mut protected)?;
            // Without this end, the backup counts as cut off.
            protected.finish()?;
        }
    }
    output.flush()
}

/// Creates a file that gets its name only once it is written and on disk.
pub fn to_file(target: &Path, write: impl FnOnce(&mut File) -> Result<()>) -> Result<()> {
    storage::refuse_existing(target)?;
    let folder = storage::folder_of(target);
    storage::remove_stale_temporaries(folder);
    let partial = Temporary::new(folder, "backup")?;
    let cannot_create = || {
        format!(
            "Could not create {}. Check the path, its permissions and the free disk space.",
            target.display()
        )
    };
    let mut file = File::options()
        .write(true)
        .open(partial.path())
        .with_context(cannot_create)?;
    write(&mut file)?;
    drop(file);
    storage::publish(partial.path(), target).with_context(cannot_create)
}

/// Puts the data of a backup in the folder. Nothing there changes unless the
/// whole backup is good.
pub fn restore(
    folder: &Path,
    input: &mut impl Read,
    passphrase: Option<&str>,
    replace: bool,
) -> Result<()> {
    storage::create_folder(folder).with_context(|| {
        format!(
            "Could not create the data folder {}. Check its path and permissions.",
            folder.display()
        )
    })?;
    let _lock = storage::lock(folder)?;
    storage::tidy(folder);
    ensure!(
        replace || storage::database_path(folder).symlink_metadata().is_err(),
        "{} already holds data. To replace it, run the command again with --replace: a copy of \
         that data is saved first.",
        folder.display()
    );

    let incoming = Temporary::new(folder, "restore")?;
    receive(input, passphrase, &incoming)?;
    storage::check_database(incoming.path()).map_err(as_a_backup)?;
    accounts::end_every_session(incoming.path())?;
    if let Some(saved) = storage::replace_database(folder, &incoming)? {
        let installation = advice::installation();
        let name = saved.copy.file_name().unwrap_or_default().to_string_lossy();
        // Every file is named: a copy of one of them alone may hold little.
        let damaged = || {
            format!(
                "saved as they were {}, as the copy {}. {}",
                advice::data_folder(installation),
                copies::copy_of(&name).unwrap_or(&name),
                advice::keep_every_file(installation, &saved.files)
            )
        };
        match saved.kind {
            Kind::Data => eprintln!(
                "The data that was there is saved {}",
                advice::saved_as(installation, &name)
            ),
            Kind::Damaged => eprintln!(
                "The data that was there is damaged. Its files are {}",
                damaged()
            ),
            Kind::Leftovers => eprintln!(
                "There was no database, but files were left beside one. They are {}",
                damaged()
            ),
        }
    }
    Ok(())
}

/// Writes the database that a backup holds into the file.
fn receive(input: &mut impl Read, passphrase: Option<&str>, into: &Temporary) -> Result<()> {
    const CANNOT_READ: &str = "Could not read the backup. Check the file, then restore again.";
    let mut start = Vec::new();
    (&mut *input)
        .take(PROTECTED.len() as u64)
        .read_to_end(&mut start)
        .context(CANNOT_READ)?;
    let protected = start == PROTECTED;
    let mut input = start.as_slice().chain(input);
    let mut file = File::options()
        .write(true)
        .open(into.path())
        .context("Could not write to the data folder. Check its permissions.")?;

    if !protected {
        return copy(&mut input, &mut file, CANNOT_READ);
    }
    let Some(passphrase) = passphrase else {
        return Err(anyhow!(
            "The backup is protected with a passphrase. Set {PASSPHRASE} to it, then restore \
             again."
        ));
    };
    let mut identity = scrypt::Identity::new(SecretString::from(passphrase.to_owned()));
    identity.set_max_work_factor(MOST_COST);
    let mut plain = Decryptor::new(input)
        .and_then(|decryptor| decryptor.decrypt(iter::once(&identity as &dyn age::Identity)))
        .map_err(not_opened)?;
    copy(&mut plain, &mut file, DAMAGED)
}

/// Copies to the end, saying which side failed.
fn copy(input: &mut impl Read, output: &mut File, cannot_read: &'static str) -> Result<()> {
    let mut buffer = vec![0; 64 * 1024];
    loop {
        let read = match input.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(read) => read,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(error).context(cannot_read),
        };
        output.write_all(&buffer[..read]).context(
            "Could not write to the data folder, so nothing was changed. Free some disk space, \
             then restore again.",
        )?;
    }
}

fn not_opened(error: DecryptError) -> anyhow::Error {
    match error {
        DecryptError::DecryptionFailed
        | DecryptError::KeyDecryptionFailed
        | DecryptError::NoMatchingKeys => anyhow!(
            "The passphrase in {PASSPHRASE} does not open this backup. Check it, then restore \
             again."
        ),
        DecryptError::ExcessiveWork { .. } => anyhow!(
            "Opening this backup needs more memory than Ritournelle uses. Open it with an age \
             program, then restore what that gives."
        ),
        error => anyhow::Error::new(error).context(DAMAGED),
    }
}

/// Says why a file was refused as a backup, without naming the temporary file
/// that was checked.
fn as_a_backup(error: anyhow::Error) -> anyhow::Error {
    match storage::flaw_in(&error) {
        Some(Flaw::Foreign) => {
            anyhow!("This is not a Ritournelle backup. Check that you chose the right file.")
        }
        Some(Flaw::Damaged) => anyhow!(DAMAGED),
        Some(Flaw::Newer) => anyhow!(
            "The backup was made by a newer version of Ritournelle. Restore it with that \
             version, or a later one."
        ),
        Some(Flaw::InUse) | None => error,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{self, Write};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;

    use tempfile::TempDir;

    use super::*;
    use crate::devices;
    use crate::storage::{Storage, now, test_data};

    const DATABASE: &str = "ritournelle.sqlite";
    const STORED: &str = "water the plants";
    const PASSPHRASE: &str = "s3cret-passphrase";

    /// A data folder with the stored text in it, and no server on it.
    fn data() -> TempDir {
        let folder = tempfile::tempdir().unwrap();
        drop(Storage::open(folder.path()).unwrap());
        test_data::write_pair(folder.path(), STORED);
        folder
    }

    fn backed_up(folder: &Path, passphrase: Option<&str>) -> Vec<u8> {
        let mut output = Vec::new();
        create(folder, &mut output, passphrase).unwrap();
        output
    }

    fn restored(
        folder: &Path,
        backup: &[u8],
        passphrase: Option<&str>,
        replace: bool,
    ) -> Result<()> {
        restore(folder, &mut &backup[..], passphrase, replace)
    }

    fn refusal(folder: &Path, backup: &[u8], passphrase: Option<&str>, replace: bool) -> String {
        let error = restored(folder, backup, passphrase, replace).unwrap_err();
        format!("{error:#}")
    }

    fn files(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn safety_copies(folder: &Path) -> Vec<String> {
        let mut names = files(folder);
        names.retain(|name| name.starts_with("before-restore-"));
        names
    }

    fn assert_only_known_files(folder: &Path) {
        for name in files(folder) {
            let known = name == DATABASE
                || name == format!("{DATABASE}-wal")
                || name == format!("{DATABASE}-shm")
                || name == "ritournelle.lock"
                || name.starts_with("before-restore-") && name.ends_with(".sqlite");
            assert!(known, "{name}");
        }
    }

    fn contains(bytes: &[u8], text: &str) -> bool {
        bytes
            .windows(text.len())
            .any(|part| part == text.as_bytes())
    }

    #[test]
    fn a_backup_made_during_writes_restores_elsewhere() {
        let folder = data();
        let done = AtomicBool::new(false);

        let backups: Vec<Vec<u8>> = thread::scope(|scope| {
            scope.spawn(|| {
                let mut round = 0;
                while !done.load(Ordering::Relaxed) {
                    round += 1;
                    test_data::write_pair(folder.path(), &format!("round {round}"));
                }
            });
            let backups = (0..10).map(|_| backed_up(folder.path(), None)).collect();
            done.store(true, Ordering::Relaxed);
            backups
        });

        for backup in backups {
            let elsewhere = tempfile::tempdir().unwrap();
            let new = elsewhere.path().join("data");
            restored(&new, &backup, None, false).unwrap();
            let (first, second) = test_data::read_pair(&new);
            assert_eq!(first, second);
            drop(Storage::open(&new).unwrap());
        }
    }

    #[test]
    fn a_protected_backup_shows_nothing_without_its_passphrase() {
        let folder = data();
        assert!(contains(&backed_up(folder.path(), None), STORED));

        let backup = backed_up(folder.path(), Some(PASSPHRASE));

        assert!(backup.starts_with(b"age-encryption.org/v1"));
        assert!(!contains(&backup, "SQLite"));
        assert!(!contains(&backup, STORED));
        let new = tempfile::tempdir().unwrap();
        let new = new.path();
        let none = refusal(new, &backup, None, false);
        assert!(none.contains("RITOURNELLE_BACKUP_PASSPHRASE"), "{none}");
        let wrong = refusal(new, &backup, Some("s3cret-wrong"), false);
        assert!(wrong.contains("does not open"), "{wrong}");
        assert!(!wrong.contains("s3cret"), "{wrong}");
        assert_eq!(files(new), ["ritournelle.lock"]);
        restored(new, &backup, Some(PASSPHRASE), false).unwrap();
        assert_eq!(test_data::read_pair(new).0, STORED);
        assert_only_known_files(new);
    }

    #[test]
    fn a_passphrase_does_not_keep_an_unprotected_backup_out() {
        let folder = data();
        let backup = backed_up(folder.path(), None);
        let new = tempfile::tempdir().unwrap();

        restored(new.path(), &backup, Some(PASSPHRASE), false).unwrap();

        assert_eq!(test_data::read_pair(new.path()).0, STORED);
    }

    #[test]
    fn refuses_a_backup_that_was_cut_off() {
        let source = data();
        let existing = data();
        let before = fs::read(existing.path().join(DATABASE)).unwrap();

        for passphrase in [None, Some(PASSPHRASE)] {
            let backup = backed_up(source.path(), passphrase);
            // Half, all but one byte, and inside the first line.
            let mut lengths = vec![backup.len() / 2, 40];
            // Without a passphrase it costs nothing to try one more.
            if passphrase.is_none() {
                lengths.push(backup.len() - 1);
            }
            for length in lengths {
                let message = refusal(existing.path(), &backup[..length], passphrase, true);

                assert!(
                    message.contains("damaged or was cut off"),
                    "{length}: {message}"
                );
                assert_eq!(fs::read(existing.path().join(DATABASE)).unwrap(), before);
                assert_eq!(safety_copies(existing.path()), Vec::<String>::new());
                assert_only_known_files(existing.path());
            }
        }
    }

    #[test]
    fn refuses_files_that_are_not_ours() {
        let folder = tempfile::tempdir().unwrap();
        let other = folder.path().join("other.sqlite");
        test_data::foreign_database(&other);
        let other = fs::read(&other).unwrap();
        let new = folder.path().join("data");

        for file in [&b"a letter, not a backup"[..], b"", &other] {
            let message = refusal(&new, file, None, false);

            assert!(message.contains("not a Ritournelle backup"), "{message}");
            assert_eq!(files(&new), ["ritournelle.lock"]);
        }
    }

    #[test]
    fn refuses_a_backup_of_a_newer_version() {
        let folder = data();
        test_data::from_a_newer_version(&folder.path().join(DATABASE));
        let backup = fs::read(folder.path().join(DATABASE)).unwrap();
        let new = tempfile::tempdir().unwrap();

        let message = refusal(new.path(), &backup, None, false);

        assert!(message.contains("newer version"), "{message}");
        assert_eq!(files(new.path()), ["ritournelle.lock"]);
    }

    #[test]
    fn existing_data_is_replaced_only_on_request_and_saved_first() {
        let backup = backed_up(data().path(), None);
        let existing = data();
        let existing = existing.path();
        test_data::write_pair(existing, "the old data");

        let message = refusal(existing, &backup, None, false);

        assert!(message.contains("--replace"), "{message}");
        assert_eq!(test_data::read_pair(existing).0, "the old data");
        assert_eq!(safety_copies(existing), Vec::<String>::new());

        restored(existing, &backup, None, true).unwrap();

        assert_eq!(test_data::read_pair(existing).0, STORED);
        let copies = safety_copies(existing);
        assert_eq!(copies.len(), 1, "{copies:?}");
        let saved = tempfile::tempdir().unwrap();
        fs::copy(existing.join(&copies[0]), saved.path().join(DATABASE)).unwrap();
        assert_eq!(test_data::read_pair(saved.path()).0, "the old data");
        assert_only_known_files(existing);
    }

    /// One that was ended after the backup would come back to life.
    #[test]
    fn restoring_a_backup_ends_every_session() {
        let (source, storage) = devices::only_a();
        let made = backed_up(source.path(), None);
        // A copy of the file by hand, which says that it has a `-wal`.
        let by_hand = {
            drop(storage);
            fs::read(source.path().join(DATABASE)).unwrap()
        };
        assert_eq!(by_hand[18..20], [2, 2]);
        let token = devices::sam().token();

        for backup in [made, by_hand] {
            let existing = data();
            let folder = existing.path();
            restored(folder, &backup, None, true).unwrap();

            // Before a server starts, and not only out of sight.
            let session = [&token.fingerprint()[..]];
            assert_eq!(devices::files_with(folder, &session), Vec::<String>::new());
            assert_only_known_files(folder);
            assert!(!folder.join(format!("{DATABASE}-wal")).exists());
            let storage = Storage::open(folder).unwrap();
            assert!(storage.caller_of(&token, now()).unwrap().is_none());
            // They sign in again, with what they had.
            let sign_in = devices::sign_in_as("sam", "sam");
            let (_, token) = storage.sign_in(&sign_in, now()).unwrap();
            let caller = storage.caller_of(&token, now()).unwrap().unwrap();
            storage.everything(&caller).unwrap();
        }
    }

    /// What a server that was killed leaves: changes that are only in `-wal`.
    #[test]
    fn changes_left_beside_the_old_data_are_saved_and_never_mixed_in() {
        let backup = backed_up(data().path(), None);
        let running = data();
        let storage = Storage::open(running.path()).unwrap();
        test_data::write_pair(running.path(), "not yet in the main file");
        let killed = tempfile::tempdir().unwrap();
        let killed = killed.path();
        for name in [DATABASE.to_owned(), format!("{DATABASE}-wal")] {
            fs::copy(running.path().join(&name), killed.join(&name)).unwrap();
        }
        drop(storage);

        restored(killed, &backup, None, true).unwrap();

        assert_eq!(test_data::read_pair(killed).0, STORED);
        let saved = tempfile::tempdir().unwrap();
        let copy = killed.join(&safety_copies(killed)[0]);
        fs::copy(copy, saved.path().join(DATABASE)).unwrap();
        assert_eq!(
            test_data::read_pair(saved.path()).0,
            "not yet in the main file"
        );
        assert_only_known_files(killed);
    }

    /// Many rows, one page of which lost half of them.
    fn silently_damaged() -> TempDir {
        let folder = data();
        test_data::many_rows(folder.path());
        test_data::halve_a_page(folder.path());
        folder
    }

    /// What a killed server leaves: its changes only in `-wal`.
    fn killed() -> TempDir {
        let running = data();
        let storage = Storage::open(running.path()).unwrap();
        test_data::many_rows(running.path());
        let folder = tempfile::tempdir().unwrap();
        for name in [DATABASE.to_owned(), format!("{DATABASE}-wal")] {
            fs::copy(running.path().join(&name), folder.path().join(&name)).unwrap();
        }
        drop(storage);
        folder
    }

    #[test]
    fn data_that_would_lose_rows_in_a_copy_is_kept_as_it_was() {
        let backup = backed_up(data().path(), None);
        let folder = silently_damaged();
        let folder = folder.path();
        let damaged = read(folder, DATABASE);

        restored(folder, &backup, None, true).unwrap();

        assert_eq!(read(folder, &damaged_copy(folder)), damaged);
        for name in safety_copies(folder) {
            assert!(name.contains("-damaged"), "{name}");
        }
    }

    #[test]
    fn a_database_that_lost_its_content_is_kept_with_its_wal() {
        let backup = backed_up(data().path(), None);
        let wal = format!("{DATABASE}-wal");
        for length in [0, 1] {
            let folder = killed();
            let folder = folder.path();
            let cut = read(folder, DATABASE)[..length].to_vec();
            fs::write(folder.join(DATABASE), &cut).unwrap();
            let log = read(folder, &wal);

            restored(folder, &backup, None, true).unwrap();

            let copy = damaged_copy(folder);
            assert_eq!(read(folder, &copy), cut, "{length}");
            assert_eq!(read(folder, &format!("{copy}-wal")), log, "{length}");
        }
    }

    fn not_backed_up(folder: &Path) -> String {
        let mut output = Vec::new();
        let error = create(folder, &mut output, None).unwrap_err();
        assert!(output.is_empty());
        for name in files(folder) {
            assert!(!name.ends_with(".partial"), "{name}");
        }
        format!("{error:#}")
    }

    /// The header says how long the database is: what follows is not part of it.
    #[test]
    fn a_database_longer_than_its_header_says_is_served_and_backed_up() {
        let folder = data();
        let folder = folder.path();
        let file = folder.join(DATABASE);
        let whole = read(folder, DATABASE);
        let page = usize::from(u16::from_be_bytes([whole[16], whole[17]]));
        let longer = [whole.as_slice(), &vec![0; page]].concat();
        fs::write(&file, &longer).unwrap();

        let backup = backed_up(folder, None);
        drop(Storage::open(folder).unwrap());

        let new = tempfile::tempdir().unwrap();
        restored(new.path(), &backup, None, false).unwrap();
        assert_eq!(test_data::read_pair(new.path()).0, STORED);
        // A backup file must have exactly the length that it says.
        let message = refusal(new.path(), &longer, None, true);
        assert!(message.contains("damaged"), "{message}");

        let cut = &whole[..whole.len() - page];
        fs::write(&file, cut).unwrap();
        let message = not_backed_up(folder);
        assert!(message.contains("is damaged"), "{message}");
        let message = format!("{:#}", Storage::open(folder).err().unwrap());
        assert!(message.contains("is damaged"), "{message}");
        assert_eq!(read(folder, DATABASE), cut);
    }

    #[test]
    fn damaged_data_gives_no_backup() {
        let silent = silently_damaged();
        let emptied = killed();
        fs::write(emptied.path().join(DATABASE), "").unwrap();
        let wal = read(emptied.path(), &format!("{DATABASE}-wal"));

        for folder in [silent.path(), emptied.path()] {
            let before = read(folder, DATABASE);

            let message = not_backed_up(folder);

            assert!(message.contains("is damaged"), "{message}");
            assert!(message.contains("earlier backups"), "{message}");
            assert!(message.contains("restore --replace"), "{message}");
            assert!(!message.contains(".partial"), "{message}");
            assert!(!message.contains("disk space"), "{message}");
            assert_eq!(read(folder, DATABASE), before);
        }
        assert_eq!(read(emptied.path(), &format!("{DATABASE}-wal")), wal);
    }

    #[test]
    fn a_backup_that_cannot_be_made_says_what_to_do_about_it() {
        let newer = data();
        test_data::from_a_newer_version(&newer.path().join(DATABASE));
        let foreign = tempfile::tempdir().unwrap();
        test_data::foreign_database(&foreign.path().join(DATABASE));
        let letter = tempfile::tempdir().unwrap();
        fs::write(letter.path().join(DATABASE), "a letter").unwrap();
        let locked = data();
        let other = test_data::lock_out(locked.path());

        for (folder, advice) in [
            (newer.path(), "Make the backup with that version"),
            (foreign.path(), "is not a Ritournelle database"),
            (letter.path(), "is not a Ritournelle database"),
            (locked.path(), "Stop that program"),
        ] {
            let message = not_backed_up(folder);

            assert!(message.contains(advice), "{message}");
            assert!(!message.contains(".partial"), "{message}");
            assert!(!message.contains("disk space"), "{message}");
        }
        drop(other);
    }

    #[test]
    fn a_passphrase_costs_the_same_memory_on_every_machine() {
        let backup = backed_up(data().path(), Some(PASSPHRASE));
        let header = String::from_utf8_lossy(&backup[..200]).into_owned();
        let line = header
            .lines()
            .find(|line| line.starts_with("-> scrypt "))
            .unwrap();
        assert!(line.ends_with(" 17"), "{line}");

        // The cost that the header of a changed file asks for.
        let at = backup.windows(4).position(|part| part == b" 17\n").unwrap();
        let new = tempfile::tempdir().unwrap();
        let asking = |cost: &[u8; 2]| {
            let mut changed = backup.clone();
            changed[at + 1..at + 3].copy_from_slice(cost);
            refusal(new.path(), &changed, Some(PASSPHRASE), false)
        };

        // 256 MiB are still spent, and then the key is wrong.
        let message = asking(b"18");
        assert!(message.contains("does not open"), "{message}");

        // More is refused before any of it is spent.
        let message = asking(b"19");
        assert!(
            message.contains("more memory than Ritournelle uses"),
            "{message}"
        );
        assert!(message.contains("age program"), "{message}");
    }

    /// An owner who deleted the database, but not the file beside it.
    #[test]
    fn a_wal_without_its_database_is_kept_and_not_applied_to_the_new_one() {
        let backup = backed_up(data().path(), None);
        let running = data();
        let storage = Storage::open(running.path()).unwrap();
        test_data::write_pair(running.path(), "from before");
        let wal = format!("{DATABASE}-wal");
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        fs::copy(running.path().join(&wal), folder.join(&wal)).unwrap();
        drop(storage);
        let log = read(folder, &wal);

        restored(folder, &backup, None, false).unwrap();

        let copies = safety_copies(folder);
        assert_eq!(copies.len(), 1, "{copies:?}");
        assert!(copies[0].ends_with("-damaged.sqlite-wal"), "{copies:?}");
        assert_eq!(read(folder, &copies[0]), log);
        assert!(!folder.join(&wal).exists());
        assert_eq!(test_data::read_pair(folder).0, STORED);
    }

    #[test]
    fn data_that_another_program_has_open_is_not_replaced() {
        let backup = backed_up(data().path(), None);
        let folder = data();
        let folder = folder.path();
        test_data::write_pair(folder, "kept");
        let other = test_data::hold_open(folder);

        // Trying again must not leave one more copy each time.
        for _ in 0..2 {
            let message = refusal(folder, &backup, None, true);

            assert!(message.contains("Stop that program"), "{message}");
            assert!(!message.contains("disk space"), "{message}");
            assert_eq!(safety_copies(folder), Vec::<String>::new());
        }
        drop(other);
        assert_eq!(test_data::read_pair(folder).0, "kept");
        assert_only_known_files(folder);
    }

    /// Overwrites a part in the middle of the file, as a failing disk might.
    fn damage(file: &Path) {
        let mut content = fs::read(file).unwrap();
        let middle = content.len() / 2;
        content[middle..middle + 8192].fill(0xAB);
        fs::write(file, content).unwrap();
    }

    fn read(folder: &Path, name: &str) -> Vec<u8> {
        fs::read(folder.join(name)).unwrap()
    }

    /// The copy of the database among those made of damaged data.
    fn damaged_copy(folder: &Path) -> String {
        let mut copies = safety_copies(folder);
        copies.retain(|name| name.ends_with("-damaged.sqlite"));
        assert_eq!(copies.len(), 1, "{:?}", files(folder));
        copies.remove(0)
    }

    #[test]
    fn damaged_data_is_kept_as_it_was_and_replaced() {
        let backup = backed_up(data().path(), None);
        let folder = data();
        let folder = folder.path();
        damage(&folder.join(DATABASE));
        let damaged = read(folder, DATABASE);

        restored(folder, &backup, None, true).unwrap();

        assert_eq!(test_data::read_pair(folder).0, STORED);
        let copy = damaged_copy(folder);
        assert_eq!(read(folder, &copy), damaged);
        // No sound copy beside it, only its own files.
        for name in safety_copies(folder) {
            assert!(name.starts_with(&copy), "{name}");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(folder.join(copy))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn what_is_beside_damaged_data_is_kept_with_it() {
        let backup = backed_up(data().path(), None);
        let running = data();
        let storage = Storage::open(running.path()).unwrap();
        test_data::write_pair(running.path(), "not yet in the main file");
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let wal = format!("{DATABASE}-wal");
        for name in [DATABASE, &wal] {
            fs::copy(running.path().join(name), folder.join(name)).unwrap();
        }
        drop(storage);
        damage(&folder.join(DATABASE));
        let (damaged, log) = (read(folder, DATABASE), read(folder, &wal));

        restored(folder, &backup, None, true).unwrap();

        assert_eq!(test_data::read_pair(folder).0, STORED);
        let copy = damaged_copy(folder);
        assert_eq!(read(folder, &copy), damaged);
        assert_eq!(read(folder, &format!("{copy}-wal")), log);
        assert!(folder.join(format!("{copy}-shm")).exists());
        for name in files(folder) {
            let beside_the_new = name.starts_with(DATABASE) && name != DATABASE;
            assert!(!beside_the_new, "{name}");
        }
    }

    /// Damage that SQLite reports as a plain error, not as a broken database.
    #[test]
    fn data_in_a_format_that_sqlite_does_not_know_is_kept_and_replaced() {
        let backup = backed_up(data().path(), None);
        let folder = data();
        let folder = folder.path();
        let mut damaged = read(folder, DATABASE);
        // The number of the schema format.
        damaged[44..48].copy_from_slice(&9_u32.to_be_bytes());
        fs::write(folder.join(DATABASE), &damaged).unwrap();

        restored(folder, &backup, None, true).unwrap();

        assert_eq!(test_data::read_pair(folder).0, STORED);
        assert_eq!(read(folder, &damaged_copy(folder)), damaged);
    }

    #[test]
    fn a_file_that_is_no_database_is_kept_and_replaced() {
        let backup = backed_up(data().path(), None);
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        fs::write(folder.join(DATABASE), "damaged beyond reading").unwrap();

        restored(folder, &backup, None, true).unwrap();

        assert_eq!(test_data::read_pair(folder).0, STORED);
        let copy = damaged_copy(folder);
        assert_eq!(read(folder, &copy), b"damaged beyond reading");
    }

    #[test]
    fn data_of_a_newer_version_is_saved_as_usual() {
        let backup = backed_up(data().path(), None);
        let folder = data();
        let folder = folder.path();
        test_data::from_a_newer_version(&folder.join(DATABASE));

        restored(folder, &backup, None, true).unwrap();

        let copies = safety_copies(folder);
        assert_eq!(copies.len(), 1, "{copies:?}");
        assert!(!copies[0].contains("damaged"), "{copies:?}");
        assert_eq!(test_data::version(&folder.join(copies[0].as_str())), 99);
        assert_eq!(test_data::read_pair(folder).0, STORED);
    }

    /// Only damage is a reason to copy the files as they are.
    #[test]
    fn data_that_cannot_be_read_for_another_reason_is_not_replaced() {
        let backup = backed_up(data().path(), None);
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        fs::create_dir(folder.join(DATABASE)).unwrap();

        let message = refusal(folder, &backup, None, true);

        assert!(message.contains("nothing was replaced"), "{message}");
        assert_eq!(safety_copies(folder), Vec::<String>::new());
        assert_eq!(files(folder), ["ritournelle.lock", DATABASE]);
    }

    #[test]
    fn a_restore_removes_unfinished_safety_copies() {
        let backup = backed_up(data().path(), None);
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let unfinished = "before-restore-20261227T000000.000Z.sqlite.partial";
        fs::write(folder.join(unfinished), "half a copy").unwrap();

        restored(folder, &backup, None, false).unwrap();

        assert_eq!(files(folder), ["ritournelle.lock", DATABASE]);
    }

    #[test]
    fn refuses_to_restore_under_a_running_server() {
        let backup = backed_up(data().path(), None);
        let folder = data();
        let _server = Storage::open(folder.path()).unwrap();

        let message = refusal(folder.path(), &backup, None, true);

        assert!(message.contains("already using"), "{message}");
        assert_eq!(safety_copies(folder.path()), Vec::<String>::new());
        assert_only_known_files(folder.path());
    }

    #[test]
    fn an_unprotected_copy_never_stays_behind() {
        let folder = data();
        let folder = folder.path();

        let backup = backed_up(folder, None);
        assert_only_known_files(folder);
        create(folder, &mut FailsAfter(1000, io::sink()), None).unwrap_err();
        assert_only_known_files(folder);
        restored(folder, &backup, None, true).unwrap();
        assert_only_known_files(folder);
        for refused in [&backup[..backup.len() / 2], b"a letter"] {
            restored(folder, refused, None, true).unwrap_err();
            assert_only_known_files(folder);
        }
    }

    /// An output that takes some bytes and then fails, as a full disk does.
    struct FailsAfter<W>(usize, W);

    impl<W: Write> Write for FailsAfter<W> {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.0 == 0 {
                return Err(io::Error::from(io::ErrorKind::StorageFull));
            }
            let taken = bytes.len().min(self.0);
            self.0 -= taken;
            self.1.write(&bytes[..taken])
        }

        fn flush(&mut self) -> io::Result<()> {
            self.1.flush()
        }
    }

    #[test]
    fn a_failed_backup_leaves_no_file() {
        let folder = data();
        let elsewhere = tempfile::tempdir().unwrap();
        let target = elsewhere.path().join("backup.ritournelle");

        let error = to_file(&target, |file| {
            create(folder.path(), &mut FailsAfter(1000, file), None)
        })
        .unwrap_err();

        let error = format!("{error:#}");
        assert!(error.contains("disk space"), "{error}");
        assert_eq!(files(elsewhere.path()), Vec::<String>::new());
        assert_only_known_files(folder.path());
    }

    #[test]
    fn a_backup_file_is_for_its_owner_and_replaces_nothing() {
        let folder = data();
        let elsewhere = tempfile::tempdir().unwrap();
        let target = elsewhere.path().join("backup.ritournelle");

        to_file(&target, |file| create(folder.path(), file, None)).unwrap();

        assert_eq!(files(elsewhere.path()), ["backup.ritournelle"]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&target).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let before = fs::read(&target).unwrap();
        let error = to_file(&target, |_| panic!("must not be written")).unwrap_err();
        assert!(error.to_string().contains("already exists"), "{error}");
        assert_eq!(fs::read(&target).unwrap(), before);
    }

    #[test]
    fn a_backup_of_nothing_creates_nothing() {
        let parent = tempfile::tempdir().unwrap();
        let empty = parent.path().join("empty");
        fs::create_dir(&empty).unwrap();

        for folder in [parent.path().join("mistyped"), empty.clone()] {
            let mut output = Vec::new();

            let error = create(&folder, &mut output, None).unwrap_err().to_string();

            assert!(error.contains("no data"), "{error}");
            assert!(output.is_empty());
        }
        assert_eq!(files(parent.path()), ["empty"]);
        assert_eq!(files(&empty), Vec::<String>::new());
    }
}
