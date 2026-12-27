//! The data folder: who may use it, how it is upgraded and copied. Only this
//! module contains SQL.

use std::fs::{self, DirBuilder, File, OpenOptions, TryLockError};
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use rusqlite::{Connection, ErrorCode, OpenFlags, TransactionBehavior};
use tracing::info;

const DATABASE: &str = "ritournelle.sqlite";
const LOCK: &str = "ritournelle.lock";

/// Marks a database file as ours ("Rito").
const APPLICATION_ID: i64 = 0x5269746F;

/// How every SQLite database file begins.
const SQLITE_HEADER: &[u8] = b"SQLite format 3\0";

/// How the data got its present form, oldest first. A released step is never
/// edited: new ones are added after it.
const STEPS: &[&str] = &["CREATE TABLE server (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        created_at INTEGER NOT NULL
    ) STRICT;
    INSERT INTO server (id, created_at) VALUES (1, unixepoch());"];

/// The opened data folder. No other server can use it until this is dropped.
pub struct Storage {
    // Fields are dropped in this order: the database closes, then the folder
    // is released.
    connection: Mutex<Connection>,
    _lock: File,
}

impl Storage {
    /// Creates the folder when missing and brings its data up to date.
    pub fn open(folder: &Path) -> Result<Self> {
        open_with(folder, STEPS)
    }

    /// Whether the database answers.
    pub fn is_well(&self) -> bool {
        // A panic elsewhere cannot leave a connection half-changed: SQLite
        // rolls back what was not committed.
        let connection = self
            .connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        connection
            .query_row("SELECT id FROM server", [], |_| Ok(()))
            .is_ok()
    }
}

#[cfg(test)]
impl Storage {
    /// Makes the database stop answering, for tests of what happens then.
    pub fn break_database(&self) {
        let connection = self.connection.lock().unwrap();
        connection.execute_batch("DROP TABLE server").unwrap();
    }
}

fn open_with(folder: &Path, steps: &[&str]) -> Result<Storage> {
    open_copying_with(folder, steps, copy_database)
}

/// The way to copy is a parameter so that tests can make it fail.
fn open_copying_with(
    folder: &Path,
    steps: &[&str],
    copy: fn(&Path, &Path) -> Result<()>,
) -> Result<Storage> {
    create_folder(folder).with_context(|| {
        format!(
            "Could not create the data folder {}. Check its path and permissions.",
            folder.display()
        )
    })?;
    let lock = lock(folder)?;

    let database = folder.join(DATABASE);
    // SQLite would create it readable by others. Its other files take the
    // permissions of this one.
    private_file()
        .create(true)
        .open(&database)
        .with_context(|| cannot_open(&database))?;
    // SQLite takes some files that are not databases, such as one of a single
    // byte, for empty ones, and would write over them.
    let start = first_bytes(&database).with_context(|| cannot_open(&database))?;
    if !start.is_empty() && start != SQLITE_HEADER {
        bail!(not_ours(&database));
    }
    let mut connection = connect(&database, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .with_context(|| cannot_open(&database))?;
    // Checked before any setting, so that a file we refuse stays as it was.
    let done = upgrades_done(&connection, &database, steps.len())?;
    configure(&connection).with_context(|| cannot_open(&database))?;

    if done < steps.len() {
        // A new database holds nothing worth a copy.
        let saved = if done == 0 {
            None
        } else {
            let purpose = format!("before-upgrade-{done}");
            let target = safety_copy_path(folder, &purpose)?;
            copy(&database, &target).with_context(|| {
                format!(
                    "Could not save a copy of the data before upgrading it, so nothing was \
                     changed. Free some disk space or check that {} can be written, then \
                     start again.",
                    folder.display()
                )
            })?;
            Some(reuse_identical(folder, &purpose, target))
        };
        if let Some(copy) = &saved {
            // The name only: the folder's path may hold the owner's name.
            let name = copy.file_name().unwrap_or_default().display();
            info!("Upgrading the data. A copy made before is in the data folder: {name}");
        }
        upgrade(&mut connection, &steps[done..], steps.len()).with_context(|| match &saved {
            Some(copy) => format!(
                "Could not upgrade the data, so nothing was changed. A copy made before is \
                     in {}. Start the previous version again and report this problem.",
                copy.display()
            ),
            None => "Could not set up the data, so nothing was changed. Check the free disk \
                         space and start again."
                .into(),
        })?;
    }

    Ok(Storage {
        connection: Mutex::new(connection),
        _lock: lock,
    })
}

/// Removes a new safety copy when an earlier one for the same purpose holds the
/// same bytes, and gives that one instead. A server that is restarted again and
/// again after a failed upgrade would otherwise fill the disk.
fn reuse_identical(folder: &Path, purpose: &str, new: PathBuf) -> PathBuf {
    match identical_copy(folder, purpose, &new) {
        Some(earlier) => {
            // One copy too many does no harm if it cannot be removed.
            let _ = fs::remove_file(&new);
            earlier
        }
        None => new,
    }
}

/// Whatever cannot be read counts as different, so that nothing is lost.
fn identical_copy(folder: &Path, purpose: &str, new: &Path) -> Option<PathBuf> {
    let prefix = format!("{purpose}-");
    let size = fs::metadata(new).ok()?.len();
    let content = fs::read(new).ok()?;
    fs::read_dir(folder)
        .ok()?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| {
            let name = path.file_name().and_then(|name| name.to_str());
            name.is_some_and(|name| name.starts_with(&prefix) && name.ends_with(".sqlite"))
        })
        .filter(|path| path != new)
        .find(|path| {
            // The size first, to read only what can match.
            fs::metadata(path).is_ok_and(|other| other.len() == size)
                && fs::read(path).is_ok_and(|other| other == content)
        })
}

/// Keeps a second server, or a restore, away from the folder while the returned
/// file stays open.
pub fn lock(folder: &Path) -> Result<File> {
    let path = folder.join(LOCK);
    let cannot = || {
        format!(
            "Could not lock {}. Check the permissions of the data folder.",
            path.display()
        )
    };
    let file = private_file()
        .create(true)
        .open(&path)
        .with_context(cannot)?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => bail!(
            "Another Ritournelle server or command is already using {}. Stop it first, then \
             try again.",
            folder.display()
        ),
        Err(TryLockError::Error(error)) => Err(error).with_context(cannot),
    }
}

/// Copies a database into a new file, also while a server writes to it. The
/// file gets its name only once it is complete and on disk.
pub fn copy_database(source: &Path, target: &Path) -> Result<()> {
    refuse_existing(target)?;
    let mut partial = target.as_os_str().to_owned();
    partial.push(".partial");
    let partial = PathBuf::from(partial);
    // What is in the way of the temporary file is removed below. Resolved, as
    // one file can be written in several ways.
    let resolved = fs::canonicalize(source).ok();
    if resolved.is_some() && resolved == fs::canonicalize(&partial).ok() {
        bail!(
            "{} is where the copy to {} would be written first. Choose another file name.",
            source.display(),
            target.display()
        );
    }
    let cannot_create = || {
        format!(
            "Could not create {}. Check the path and its permissions.",
            partial.display()
        )
    };
    // One that an interrupted copy left behind is of no use.
    match fs::remove_file(&partial) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            return Err(error).with_context(cannot_create);
        }
        _ => {}
    }
    private_file()
        .create_new(true)
        .open(&partial)
        .with_context(cannot_create)?;

    let copied = vacuum_into(source, &partial).and_then(|()| publish(&partial, target));
    if copied.is_err() {
        // If removing it fails too, the first error is the one to report.
        let _ = fs::remove_file(&partial);
    }
    copied.with_context(|| {
        format!(
            "Could not copy {} to {}. Check that the first is a database and that there is \
             enough disk space.",
            source.display(),
            target.display()
        )
    })
}

fn refuse_existing(target: &Path) -> Result<()> {
    // Not `exists`, which says no for a link that leads nowhere.
    if target.symlink_metadata().is_ok() {
        bail!(
            "{} already exists. Choose another file name.",
            target.display()
        );
    }
    Ok(())
}

/// Gives a finished copy its real name.
fn publish(partial: &Path, target: &Path) -> Result<()> {
    OpenOptions::new().write(true).open(partial)?.sync_all()?;
    // Renaming replaces a file, so look again: the copy may have taken long.
    refuse_existing(target)?;
    fs::rename(partial, target)?;
    // Makes the new name itself last through a power cut. Windows cannot open a
    // folder for this, and not every file system can sync one.
    #[cfg(unix)]
    if let Some(folder) = target.parent() {
        let folder = if folder.as_os_str().is_empty() {
            Path::new(".")
        } else {
            folder
        };
        let _ = File::open(folder).and_then(|folder| folder.sync_all());
    }
    Ok(())
}

/// Refuses a file that is not ours, is damaged, or comes from a newer version.
#[cfg_attr(not(test), expect(dead_code, reason = "used by `restore`"))]
pub fn check_database(file: &Path) -> Result<()> {
    if first_bytes(file).with_context(|| cannot_open(file))? != SQLITE_HEADER {
        bail!(not_ours(file));
    }
    let connection =
        connect(file, OpenFlags::SQLITE_OPEN_READ_ONLY).with_context(|| cannot_open(file))?;
    if upgrades_done(&connection, file, STEPS.len())? == 0 {
        bail!(not_ours(file));
    }
    let damaged = || format!("{} is damaged. Use another copy.", file.display());
    let result: String = connection
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .with_context(damaged)?;
    if result != "ok" {
        bail!(damaged());
    }
    Ok(())
}

/// A file name for a copy made before something risky, unique by its time.
pub fn safety_copy_path(folder: &Path, purpose: &str) -> Result<PathBuf> {
    // SQLite knows the date, which spares a date library. No colons: Windows
    // does not allow them in file names.
    let time: String = Connection::open_in_memory()?.query_row(
        "SELECT strftime('%Y%m%dT%H%M%fZ', 'now')",
        [],
        |row| row.get(0),
    )?;
    Ok(folder.join(format!("{purpose}-{time}.sqlite")))
}

/// How many upgrade steps a database has been through; 0 for an empty one.
fn upgrades_done(connection: &Connection, file: &Path, known: usize) -> Result<usize> {
    let number = |query| {
        connection
            .query_row(query, [], |row| row.get::<_, i64>(0))
            .map_err(|error| {
                let message = read_failure(file, &error);
                anyhow::Error::new(error).context(message)
            })
    };
    let id = number("PRAGMA application_id")?;
    let version = number("PRAGMA user_version")?;
    let empty = id == 0 && version == 0 && number("SELECT count(*) FROM sqlite_schema")? == 0;
    if id != APPLICATION_ID && !empty {
        bail!(not_ours(file));
    }
    match usize::try_from(version) {
        Ok(done) if done <= known => Ok(done),
        _ => bail!(
            "{} was written by a newer version of Ritournelle. Start that version, or a later \
             one.",
            file.display()
        ),
    }
}

/// What to tell the owner when a database cannot be read. Calling our own data
/// foreign could make them move or delete it, so only SQLite's word counts.
fn read_failure(file: &Path, error: &rusqlite::Error) -> String {
    match error.sqlite_error_code() {
        Some(ErrorCode::NotADatabase) => not_ours(file),
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => format!(
            "Another program is using {}. Stop that program, then try again.",
            file.display()
        ),
        _ => format!(
            "{} cannot be read or written. Check its permissions, the free disk space and the \
             disk itself.",
            file.display()
        ),
    }
}

/// Runs the pending steps in one transaction: all of them happen, or none.
fn upgrade(connection: &mut Connection, pending: &[&str], version: usize) -> Result<()> {
    // Off, so that rebuilding a table does not delete the rows that point to it.
    // SQLite ignores this setting inside a transaction.
    connection.pragma_update(None, "foreign_keys", false)?;
    let upgraded = run_steps(connection, pending, version);
    connection.pragma_update(None, "foreign_keys", true)?;
    upgraded
}

fn run_steps(connection: &mut Connection, pending: &[&str], version: usize) -> Result<()> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    for step in pending {
        transaction.execute_batch(step)?;
    }
    if transaction
        .prepare("PRAGMA foreign_key_check")?
        .exists([])?
    {
        bail!("a row refers to another row that does not exist");
    }
    transaction.pragma_update(None, "application_id", APPLICATION_ID)?;
    transaction.pragma_update(None, "user_version", i64::try_from(version)?)?;
    transaction.commit()?;
    Ok(())
}

/// The first bytes of a file, fewer if it is shorter. Not for a database that
/// this program has open: closing the file would drop SQLite's locks on it.
fn first_bytes(file: &Path) -> io::Result<Vec<u8>> {
    let mut start = Vec::new();
    File::open(file)?
        .take(SQLITE_HEADER.len() as u64)
        .read_to_end(&mut start)?;
    Ok(start)
}

/// Opens an existing file; the path is never read as a URI.
fn connect(file: &Path, access: OpenFlags) -> Result<Connection> {
    let connection = Connection::open_with_flags(file, access)?;
    connection.busy_timeout(Duration::from_secs(5))?;
    Ok(connection)
}

fn configure(connection: &Connection) -> Result<()> {
    connection.pragma_update(None, "journal_mode", "WAL")?;
    connection.pragma_update(None, "synchronous", "NORMAL")?;
    connection.pragma_update(None, "foreign_keys", true)?;
    connection.pragma_update(None, "secure_delete", true)?;
    Ok(())
}

fn vacuum_into(source: &Path, target: &Path) -> Result<()> {
    let target = target.to_str().context("the file name is not valid text")?;
    connect(source, OpenFlags::SQLITE_OPEN_READ_WRITE)?.execute("VACUUM INTO ?1", [target])?;
    Ok(())
}

/// Creates the folder for its owner only. One that exists is left as it is: it
/// may hold more than our data.
fn create_folder(folder: &Path) -> io::Result<()> {
    let mut builder = DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder)
}

/// Options to write a file that only its owner can read, once created.
fn private_file() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
}

fn cannot_open(file: &Path) -> String {
    format!(
        "Could not open {}. Check that it exists and can be read and written.",
        file.display()
    )
}

fn not_ours(file: &Path) -> String {
    format!(
        "{} is not a Ritournelle database. Check that you chose the right file or data folder.",
        file.display()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::anyhow;

    const SECOND_STEP: &str = "CREATE TABLE chore (name TEXT NOT NULL) STRICT;";

    fn one_step() -> Vec<&'static str> {
        vec![STEPS[0]]
    }

    fn two_steps() -> Vec<&'static str> {
        vec![STEPS[0], SECOND_STEP]
    }

    fn database(folder: &Path) -> Connection {
        Connection::open(folder.join(DATABASE)).unwrap()
    }

    fn number(connection: &Connection, query: &str) -> i64 {
        connection.query_row(query, [], |row| row.get(0)).unwrap()
    }

    fn version(file: &Path) -> i64 {
        number(&Connection::open(file).unwrap(), "PRAGMA user_version")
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
        names.retain(|name| name.starts_with("before-"));
        names
    }

    fn message(result: anyhow::Result<Storage>) -> String {
        format!("{:#}", result.err().unwrap())
    }

    #[test]
    fn creates_a_data_folder_and_opens_it_again() {
        let parent = tempfile::tempdir().unwrap();
        let folder = parent.path().join("some").join("data");

        drop(Storage::open(&folder).unwrap());
        let storage = Storage::open(&folder).unwrap();

        assert!(storage.is_well());
        assert_eq!(version(&folder.join(DATABASE)), STEPS.len() as i64);
    }

    #[test]
    fn an_upgrade_keeps_the_data_and_saves_a_copy_first() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        drop(open_with(folder, &one_step()).unwrap());
        database(folder)
            .execute("UPDATE server SET created_at = 7", [])
            .unwrap();
        let (log, _guard) = crate::log::captured::start("info");

        drop(open_with(folder, &two_steps()).unwrap());

        let kept = number(&database(folder), "SELECT created_at FROM server");
        assert_eq!(kept, 7);
        assert_eq!(version(&folder.join(DATABASE)), 2);
        let copies = safety_copies(folder);
        assert_eq!(copies.len(), 1, "{copies:?}");
        let log = log.text();
        assert!(log.contains("Upgrading the data"), "{log}");
        assert!(log.contains(&copies[0]), "{log}");
        // The folder's path may hold the owner's name.
        assert!(!log.contains(folder.to_str().unwrap()), "{log}");
        assert!(copies[0].starts_with("before-upgrade-1-"), "{copies:?}");
        assert!(copies[0].ends_with(".sqlite"), "{copies:?}");
        let copy = folder.join(&copies[0]);
        check_database(&copy).unwrap();
        assert_eq!(version(&copy), 1);
    }

    #[test]
    fn a_new_folder_gets_no_safety_copy() {
        let folder = tempfile::tempdir().unwrap();

        drop(open_with(folder.path(), &two_steps()).unwrap());

        assert_eq!(safety_copies(folder.path()), Vec::<String>::new());
    }

    #[test]
    fn a_failed_upgrade_changes_nothing_and_names_the_copy() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        drop(open_with(folder, &one_step()).unwrap());
        let broken = "CREATE TABLE chore (name TEXT) STRICT; this is not SQL;";

        let error = message(open_with(folder, &[STEPS[0], broken]));

        assert!(error.contains("before-upgrade-1-"), "{error}");
        assert_eq!(version(&folder.join(DATABASE)), 1);
        let tables = number(
            &database(folder),
            "SELECT count(*) FROM sqlite_schema WHERE name = 'chore'",
        );
        assert_eq!(tables, 0);
    }

    #[test]
    fn no_upgrade_starts_when_the_copy_cannot_be_written() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        drop(open_with(folder, &one_step()).unwrap());

        let error = message(open_copying_with(folder, &two_steps(), |_, _| {
            Err(anyhow!("the disk is full"))
        }));

        assert!(error.contains("nothing was changed"), "{error}");
        assert!(error.contains("the disk is full"), "{error}");
        assert_eq!(version(&folder.join(DATABASE)), 1);
    }

    #[test]
    fn refuses_data_of_a_newer_version() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        drop(Storage::open(folder).unwrap());
        database(folder)
            .pragma_update(None, "user_version", 99)
            .unwrap();
        let before = files(folder);

        let error = message(Storage::open(folder));

        assert!(error.contains("newer version"), "{error}");
        assert_eq!(files(folder), before);
        let checked = check_database(&folder.join(DATABASE)).unwrap_err();
        assert!(checked.to_string().contains("newer version"), "{checked}");
    }

    #[test]
    fn refuses_a_database_that_is_not_ours() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        database(folder)
            .execute_batch("CREATE TABLE other (x)")
            .unwrap();
        let before = fs::read(folder.join(DATABASE)).unwrap();

        let error = message(Storage::open(folder));

        assert!(error.contains("not a Ritournelle database"), "{error}");
        assert_eq!(fs::read(folder.join(DATABASE)).unwrap(), before);
        let checked = check_database(&folder.join(DATABASE)).unwrap_err();
        assert!(
            checked.to_string().contains("not a Ritournelle database"),
            "{checked}"
        );

        fs::write(folder.join(DATABASE), "a letter, not a database").unwrap();
        let error = message(Storage::open(folder));
        assert!(error.contains("not a Ritournelle database"), "{error}");
    }

    #[test]
    fn only_one_server_uses_a_folder() {
        let folder = tempfile::tempdir().unwrap();
        let first = Storage::open(folder.path()).unwrap();

        let error = message(Storage::open(folder.path()));

        assert!(error.contains("already using"), "{error}");
        drop(first);
        Storage::open(folder.path()).unwrap();
    }

    #[test]
    fn a_copy_never_replaces_a_file() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let _storage = Storage::open(folder).unwrap();
        let target = folder.join("copy.sqlite");
        fs::write(&target, "x").unwrap();

        let error = copy_database(&folder.join(DATABASE), &target).unwrap_err();

        assert!(error.to_string().contains("already exists"), "{error}");
        assert_eq!(fs::read_to_string(&target).unwrap(), "x");

        // A copy that fails leaves no file that could pass for a good one.
        let letter = folder.join("letter.txt");
        fs::write(&letter, "a letter, not a database").unwrap();
        let unfinished = folder.join("unfinished.sqlite");
        copy_database(&letter, &unfinished).unwrap_err();
        assert!(!unfinished.exists());
    }

    fn partial_files(folder: &Path) -> Vec<String> {
        let mut names = files(folder);
        names.retain(|name| name.contains(".partial"));
        names
    }

    #[test]
    fn a_copy_leaves_no_temporary_file() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let _storage = Storage::open(folder).unwrap();
        let copy = folder.join("copy.sqlite");

        copy_database(&folder.join(DATABASE), &copy).unwrap();

        check_database(&copy).unwrap();
        assert_eq!(partial_files(folder), Vec::<String>::new());
    }

    #[test]
    fn a_failed_copy_leaves_no_file_at_all() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let letter = folder.join("letter.txt");
        fs::write(&letter, "a letter, not a database").unwrap();

        copy_database(&letter, &folder.join("copy.sqlite")).unwrap_err();

        assert_eq!(files(folder), ["letter.txt"]);
    }

    #[test]
    fn what_an_interrupted_copy_left_does_not_block_the_next() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let _storage = Storage::open(folder).unwrap();
        fs::write(folder.join("copy.sqlite.partial"), "half a copy").unwrap();
        let copy = folder.join("copy.sqlite");

        copy_database(&folder.join(DATABASE), &copy).unwrap();

        check_database(&copy).unwrap();
        assert_eq!(partial_files(folder), Vec::<String>::new());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&copy).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    const ROOMS: &str = "CREATE TABLE room (id INTEGER PRIMARY KEY) STRICT;
        CREATE TABLE chore (
            room INTEGER NOT NULL REFERENCES room (id) ON DELETE CASCADE
        ) STRICT;
        INSERT INTO room (id) VALUES (1);
        INSERT INTO chore (room) VALUES (1);";

    #[test]
    fn rebuilding_a_parent_table_keeps_the_child_rows() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        drop(open_with(folder, &[STEPS[0], ROOMS]).unwrap());
        let rebuild = "CREATE TABLE new_room (id INTEGER PRIMARY KEY, name TEXT) STRICT;
            INSERT INTO new_room (id) SELECT id FROM room;
            DROP TABLE room;
            ALTER TABLE new_room RENAME TO room;";

        drop(open_with(folder, &[STEPS[0], ROOMS, rebuild]).unwrap());

        let chores = number(&database(folder), "SELECT count(*) FROM chore");
        assert_eq!(chores, 1);
    }

    #[test]
    fn an_upgrade_that_leaves_an_orphan_changes_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        drop(open_with(folder, &[STEPS[0], ROOMS]).unwrap());
        let orphaning = "DELETE FROM room;";

        let error = message(open_with(folder, &[STEPS[0], ROOMS, orphaning]));

        assert!(error.contains("nothing was changed"), "{error}");
        assert!(error.contains("before-upgrade-2-"), "{error}");
        let mut connection = database(folder);
        assert_eq!(number(&connection, "PRAGMA user_version"), 2);
        assert_eq!(number(&connection, "SELECT count(*) FROM room"), 1);
        assert_eq!(number(&connection, "SELECT count(*) FROM chore"), 1);

        // The connection that tried it checks foreign keys again.
        connection
            .pragma_update(None, "foreign_keys", true)
            .unwrap();
        upgrade(&mut connection, &[orphaning], 3).unwrap_err();
        assert_eq!(number(&connection, "PRAGMA foreign_keys"), 1);
    }

    #[test]
    fn foreign_keys_are_checked_once_open() {
        let folder = tempfile::tempdir().unwrap();

        let storage = open_with(folder.path(), &two_steps()).unwrap();

        let connection = storage.connection.lock().unwrap();
        assert_eq!(number(&connection, "PRAGMA foreign_keys"), 1);
    }

    #[test]
    fn refuses_a_file_that_is_no_database_and_leaves_it() {
        for content in ["x", "a letter, not a database"] {
            let folder = tempfile::tempdir().unwrap();
            let file = folder.path().join(DATABASE);
            fs::write(&file, content).unwrap();

            let error = message(Storage::open(folder.path()));

            assert!(error.contains("not a Ritournelle database"), "{error}");
            assert_eq!(fs::read_to_string(&file).unwrap(), content);
            let checked = check_database(&file).unwrap_err().to_string();
            assert!(checked.contains("not a Ritournelle database"), "{checked}");
        }
    }

    #[test]
    fn an_empty_file_does_not_pass_the_check() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("empty.sqlite");
        fs::write(&file, "").unwrap();

        let error = check_database(&file).unwrap_err().to_string();

        assert!(error.contains("not a Ritournelle database"), "{error}");
    }

    #[test]
    fn a_locked_database_is_not_called_foreign() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        drop(Storage::open(folder).unwrap());
        let other = database(folder);
        other
            .execute_batch("PRAGMA locking_mode = EXCLUSIVE; BEGIN EXCLUSIVE;")
            .unwrap();
        let file = folder.join(DATABASE);
        let connection = connect(&file, OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
        // No need to wait for a lock that will not be released.
        connection.busy_timeout(Duration::ZERO).unwrap();

        let error = upgrades_done(&connection, &file, STEPS.len()).unwrap_err();

        let error = format!("{error:#}");
        assert!(!error.contains("not a Ritournelle database"), "{error}");
        assert!(error.contains("Another program is using"), "{error}");
        assert!(error.contains("Stop that program"), "{error}");
    }

    #[test]
    fn only_sqlite_saying_so_makes_a_file_foreign() {
        use rusqlite::ffi;

        let say = |code| {
            let error = rusqlite::Error::SqliteFailure(ffi::Error::new(code), None);
            read_failure(Path::new("data.sqlite"), &error)
        };

        assert!(say(ffi::SQLITE_NOTADB).contains("not a Ritournelle database"));
        for busy in [ffi::SQLITE_BUSY, ffi::SQLITE_LOCKED] {
            assert!(say(busy).contains("Another program is using"));
        }
        for other in [ffi::SQLITE_IOERR, ffi::SQLITE_FULL, ffi::SQLITE_CANTOPEN] {
            let message = say(other);
            assert!(message.contains("cannot be read or written"), "{message}");
            assert!(message.contains("disk space"), "{message}");
        }
    }

    #[test]
    fn a_copy_never_removes_its_source() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        drop(Storage::open(folder).unwrap());
        let source = folder.join("copy.sqlite.partial");
        fs::rename(folder.join(DATABASE), &source).unwrap();
        fs::create_dir(folder.join("other")).unwrap();
        // The same file, written another way.
        let roundabout = folder.join("other/../copy.sqlite.partial");

        for source_as_given in [&source, &roundabout] {
            let error = copy_database(source_as_given, &folder.join("copy.sqlite"))
                .unwrap_err()
                .to_string();

            assert!(error.contains("Choose another file name"), "{error}");
            check_database(&source).unwrap();
        }
    }

    /// Opens a folder of one step with an upgrade that fails; gives the message.
    fn fail_to_upgrade(folder: &Path) -> String {
        // Copies are named by their time, to the millisecond.
        std::thread::sleep(Duration::from_millis(5));
        message(open_with(folder, &[STEPS[0], "this is not SQL;"]))
    }

    #[test]
    fn failing_again_on_unchanged_data_adds_no_copy() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        drop(open_with(folder, &one_step()).unwrap());

        let first = fail_to_upgrade(folder);
        let second = fail_to_upgrade(folder);

        let copies = safety_copies(folder);
        assert_eq!(copies.len(), 1, "{copies:?}");
        assert!(first.contains(&copies[0]), "{first}");
        assert!(second.contains(&copies[0]), "{second}");
    }

    #[test]
    fn failing_again_on_changed_data_keeps_both_copies() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        drop(open_with(folder, &one_step()).unwrap());

        let first = fail_to_upgrade(folder);
        database(folder)
            .execute("UPDATE server SET created_at = 7", [])
            .unwrap();
        let second = fail_to_upgrade(folder);

        let copies = safety_copies(folder);
        assert_eq!(copies.len(), 2, "{copies:?}");
        assert!(first.contains(&copies[0]), "{first}");
        assert!(second.contains(&copies[1]), "{second}");
    }

    #[cfg(unix)]
    #[test]
    fn other_users_cannot_read_the_data() {
        use std::os::unix::fs::PermissionsExt;

        fn mode(path: &Path) -> u32 {
            fs::metadata(path).unwrap().permissions().mode() & 0o777
        }

        let parent = tempfile::tempdir().unwrap();
        let folder = parent.path().join("data");
        drop(open_with(&folder, &one_step()).unwrap());
        let _storage = open_with(&folder, &two_steps()).unwrap();

        assert_eq!(mode(&folder), 0o700);
        let names = files(&folder);
        assert!(names.iter().any(|name| name == "ritournelle.lock"));
        assert_eq!(safety_copies(&folder).len(), 1);
        for name in names {
            assert_eq!(mode(&folder.join(&name)), 0o600, "{name}");
        }
    }
}
