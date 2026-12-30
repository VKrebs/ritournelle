//! The data folder: who may use it, how it is upgraded and copied. Only this
//! module contains SQL.

use std::cmp::Ordering;
use std::error::Error;
use std::fmt;
use std::fs::{self, DirBuilder, File, OpenOptions, TryLockError};
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail, ensure};
use rusqlite::config::DbConfig;
use rusqlite::{Connection, ErrorCode, OpenFlags, TransactionBehavior};
use tracing::info;

use crate::advice;

pub mod households;

const DATABASE: &str = "ritournelle.sqlite";
const LOCK: &str = "ritournelle.lock";

/// Marks a database file as ours ("Rito").
const APPLICATION_ID: i64 = 0x5269746F;

/// How every SQLite database file begins.
const SQLITE_HEADER: &[u8] = b"SQLite format 3\0";

/// How the data got its present form, oldest first. A released step is never
/// edited: new ones are added after it.
const STEPS: &[&str] = &[
    "CREATE TABLE server (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        created_at INTEGER NOT NULL
    ) STRICT;
    INSERT INTO server (id, created_at) VALUES (1, unixepoch());",
    // `member` and `invitation` name their household in every key, so that no
    // row can point into another one.
    "CREATE TABLE household (
        id BLOB PRIMARY KEY CHECK (length(id) = 16),
        created_at INTEGER NOT NULL
    ) STRICT;
    CREATE TABLE account (
        id BLOB PRIMARY KEY CHECK (length(id) = 16),
        user_name TEXT NOT NULL UNIQUE,
        created_at INTEGER NOT NULL
    ) STRICT;
    CREATE TABLE member (
        household_id BLOB NOT NULL REFERENCES household (id),
        id BLOB NOT NULL CHECK (length(id) = 16),
        account_id BLOB UNIQUE REFERENCES account (id),
        manager INTEGER NOT NULL CHECK (manager IN (0, 1)),
        PRIMARY KEY (household_id, id),
        -- A manager signs in.
        CHECK (manager = 0 OR account_id IS NOT NULL)
    ) STRICT;
    CREATE TABLE invitation (
        household_id BLOB NOT NULL REFERENCES household (id),
        id BLOB NOT NULL CHECK (length(id) = 16),
        member_id BLOB,
        invited_by BLOB NOT NULL,
        proof BLOB NOT NULL UNIQUE CHECK (length(proof) = 32),
        created_at INTEGER NOT NULL,
        expires_at INTEGER NOT NULL,
        PRIMARY KEY (household_id, id),
        FOREIGN KEY (household_id, member_id) REFERENCES member (household_id, id),
        FOREIGN KEY (household_id, invited_by) REFERENCES member (household_id, id)
    ) STRICT;",
    // Until this step nobody could sign in, so no server has a member. If one had,
    // the first check would fail and leave everything as it was.
    //
    // Zeros stand for an identifier that could not be read: nothing has it.
    "CREATE TABLE nobody (rows INTEGER CHECK (rows = 0)) STRICT;
    INSERT INTO nobody SELECT count(*) FROM member;
    INSERT INTO nobody SELECT count(*) FROM invitation;
    DROP TABLE nobody;
    DROP TABLE invitation;
    DROP TABLE member;
    -- The signed list of members, as it was sent. The two tables after it follow it.
    CREATE TABLE roster_entry (
        household_id BLOB NOT NULL REFERENCES household (id)
            CHECK (household_id <> zeroblob(16)),
        number INTEGER NOT NULL CHECK (number >= 1),
        content BLOB NOT NULL,
        signature BLOB NOT NULL CHECK (length(signature) = 3373),
        second BLOB CHECK (length(second) = 3373),
        -- By the clock of this server, for the limits on how fast the list grows.
        received_at INTEGER NOT NULL,
        PRIMARY KEY (household_id, number)
    ) STRICT;
    CREATE TABLE member (
        household_id BLOB NOT NULL REFERENCES household (id)
            CHECK (household_id <> zeroblob(16)),
        id BLOB NOT NULL CHECK (length(id) = 16 AND id <> zeroblob(16)),
        account_id BLOB UNIQUE REFERENCES account (id),
        manager INTEGER NOT NULL CHECK (manager IN (0, 1)),
        PRIMARY KEY (household_id, id),
        -- A manager signs in.
        CHECK (manager = 0 OR account_id IS NOT NULL)
    ) STRICT;
    CREATE TABLE invitation (
        household_id BLOB NOT NULL REFERENCES household (id),
        id BLOB NOT NULL CHECK (length(id) = 16 AND id <> zeroblob(16)),
        member_id BLOB,
        invited_by BLOB NOT NULL,
        -- As in the list, so that a server which starts can delete what has expired
        -- without reading the list of every household.
        expires_at INTEGER NOT NULL,
        PRIMARY KEY (household_id, id),
        FOREIGN KEY (household_id, member_id) REFERENCES member (household_id, id),
        FOREIGN KEY (household_id, invited_by) REFERENCES member (household_id, id)
    ) STRICT;
    -- Each household key, locked for a member or an invitation, and gone with them.
    CREATE TABLE key_lock (
        household_id BLOB NOT NULL REFERENCES household (id),
        key_number INTEGER NOT NULL CHECK (key_number >= 1),
        member_id BLOB,
        invitation_id BLOB,
        locked BLOB NOT NULL CHECK (length(locked) = 1169),
        CHECK ((member_id IS NULL) <> (invitation_id IS NULL)),
        UNIQUE (household_id, member_id, key_number),
        UNIQUE (household_id, invitation_id, key_number),
        FOREIGN KEY (household_id, member_id)
            REFERENCES member (household_id, id) ON DELETE CASCADE,
        FOREIGN KEY (household_id, invitation_id)
            REFERENCES invitation (household_id, id) ON DELETE CASCADE
    ) STRICT;
    CREATE TABLE older_key (
        household_id BLOB NOT NULL REFERENCES household (id)
            CHECK (household_id <> zeroblob(16)),
        number INTEGER NOT NULL CHECK (number >= 1),
        sealed_with INTEGER NOT NULL CHECK (sealed_with > number),
        -- Who sent it. The server cannot tell a false one, so nobody takes the place of
        -- another. Not linked to `member`: a right one is needed also when they are gone.
        sent_by BLOB NOT NULL CHECK (length(sent_by) = 16 AND sent_by <> zeroblob(16)),
        sealed BLOB NOT NULL CHECK (length(sealed) = 73),
        PRIMARY KEY (household_id, sealed_with, number, sent_by)
    ) STRICT;
    CREATE TABLE record (
        household_id BLOB NOT NULL REFERENCES household (id)
            CHECK (household_id <> zeroblob(16)),
        -- Whose it is: a member's identifier, or no bytes for the household's own.
        -- Not linked to `member`: the record of a removed one stays, unless they
        -- are forgotten.
        slot BLOB NOT NULL
            CHECK (length(slot) = 0 OR (length(slot) = 16 AND slot <> zeroblob(16))),
        version INTEGER NOT NULL CHECK (version >= 1),
        key_number INTEGER NOT NULL CHECK (key_number >= 1),
        sealed BLOB NOT NULL
            CHECK (length(sealed) BETWEEN 8192 AND 32768 AND length(sealed) % 8192 = 0),
        PRIMARY KEY (household_id, slot)
    ) STRICT;",
];

/// How the names of temporary files begin and end, and what SQLite adds to the
/// names of the files that it puts beside a database.
const RESTORE: &str = "restore-";
const TEMPORARY_WORK: [&str; 2] = ["backup-", RESTORE];
const TEMPORARY_END: &str = ".partial";
pub const BESIDE: [&str; 3] = ["-wal", "-shm", "-journal"];

/// How the names of safety copies begin, and how those of unfinished ones end.
pub const SAFETY_COPIES: [&str; 2] = ["before-upgrade-", "before-restore-"];
const UNFINISHED_SAFETY_COPY: &str = ".sqlite.partial";

/// How long a question to the database waits for another program.
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// Old enough that no command can still be writing it.
const LEFT_BY_A_CRASH: Duration = Duration::from_secs(24 * 3600);

/// Why a file cannot be used as a database of ours.
#[derive(Debug, Clone, Copy)]
pub enum Flaw {
    Foreign,
    Damaged,
    Newer,
    /// Another program has it open, so it cannot be read or changed now.
    InUse,
}

/// A file that was refused, so that a caller can say why in its own words.
#[derive(Debug)]
pub struct Refused {
    pub flaw: Flaw,
    message: String,
}

impl fmt::Display for Refused {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for Refused {}

/// A file for the work of one run, readable by its owner only, and removed when
/// dropped. Its name is its own, so that two commands never share one.
pub struct Temporary(PathBuf);

impl Temporary {
    /// `work` is `backup` or `restore`.
    pub fn new(folder: &Path, work: &str) -> Result<Self> {
        let random: String = Connection::open_in_memory()?.query_row(
            "SELECT lower(hex(randomblob(8)))",
            [],
            |row| row.get(0),
        )?;
        let path = folder.join(format!("{work}-{random}{TEMPORARY_END}"));
        private_file()
            .create_new(true)
            .open(&path)
            .with_context(|| {
                format!(
                    "Could not create {}. Check the path, its permissions and the free disk \
                     space.",
                    path.display()
                )
            })?;
        Ok(Temporary(path))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        // What cannot be removed now is removed as a leftover later.
        let _ = fs::remove_file(&self.0);
        for end in BESIDE {
            let _ = fs::remove_file(beside(&self.0, end));
        }
    }
}

/// Removes the temporary files that a crash left in a folder. Only names that
/// this program makes: the folder of a backup may hold anything.
pub fn remove_stale_temporaries(folder: &Path) {
    // Tidying is no reason to fail what the owner asked for.
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let ours = entry.file_name().to_str().is_some_and(is_temporary);
        let old = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .ok()
            .and_then(|modified| SystemTime::now().duration_since(modified).ok())
            .is_some_and(|age| age > LEFT_BY_A_CRASH);
        if ours && old {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn is_temporary(name: &str) -> bool {
    let name = BESIDE
        .iter()
        .find_map(|end| name.strip_suffix(end))
        .unwrap_or(name);
    TEMPORARY_WORK
        .iter()
        .find_map(|work| name.strip_prefix(work))
        .and_then(|rest| rest.strip_suffix(TEMPORARY_END))
        .is_some_and(|random| {
            random.len() == 16 && random.bytes().all(|byte| byte.is_ascii_hexdigit())
        })
}

/// Removes the safety copies that a crash left unfinished, however young. Only
/// with the folder locked: then nobody can still be writing one.
fn remove_unfinished_safety_copies(folder: &Path) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        if entry
            .file_name()
            .to_str()
            .is_some_and(is_unfinished_safety_copy)
        {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn is_unfinished_safety_copy(name: &str) -> bool {
    let name = BESIDE
        .iter()
        .find_map(|end| name.strip_suffix(end))
        .unwrap_or(name);
    SAFETY_COPIES.iter().any(|start| name.starts_with(start))
        && name.ends_with(UNFINISHED_SAFETY_COPY)
}

/// Removes the temporary files of restores that were interrupted, however
/// young: they hold data that is no longer protected. Only with the folder
/// locked: every restore makes them under that lock.
fn remove_unfinished_restores(folder: &Path) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name();
        if name
            .to_str()
            .is_some_and(|name| name.starts_with(RESTORE) && is_temporary(name))
        {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Removes what a crash left in a data folder that the caller has locked.
pub fn tidy(folder: &Path) {
    remove_stale_temporaries(folder);
    remove_unfinished_restores(folder);
    remove_unfinished_safety_copies(folder);
}

/// A file name with something added to its end.
fn beside(file: &Path, end: &str) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(end);
    PathBuf::from(name)
}

/// Tells the time, in whole seconds since 1970. Tests have one of their own, so that
/// what they compare does not depend on when it was made.
pub type Clock = fn() -> i64;

/// The clock of the machine.
pub fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.unwrap_or_default().as_secs() as i64
}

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
        let storage = open_with(folder, STEPS)?;
        storage.clear_the_past(now());
        Ok(storage)
    }

    /// Whether the database answers.
    pub fn is_well(&self) -> bool {
        self.connection()
            .query_row("SELECT id FROM server", [], |_| Ok(()))
            .is_ok()
    }

    fn connection(&self) -> MutexGuard<'_, Connection> {
        // A panic elsewhere cannot leave a connection half-changed: SQLite
        // rolls back what was not committed.
        self.connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
impl Storage {
    /// Makes every question to the database wait until the result is dropped.
    pub fn hold_database(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.connection.lock().unwrap()
    }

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
    tidy(folder);

    let database = database_path(folder);
    // SQLite would create it readable by others. Its other files take the
    // permissions of this one.
    private_file()
        .create(true)
        .open(&database)
        .with_context(|| cannot_open(&database))?;
    check_files(&database)?;
    let mut connection = connect_keeping_wal(&database).with_context(|| cannot_open(&database))?;
    // Checked before any setting, so that a file we refuse stays as it was.
    let done = upgrades_done(&connection, &database, steps.len())?;
    // Damaged data is not upgraded: neither its copy nor the result would hold
    // all of it. A new database has nothing to check.
    if 0 < done && done < steps.len() {
        check_content(&connection, &database)?;
    }
    // Accepted: from now on, closing folds `-wal` into the database as usual.
    keep_wal(&connection, false)?;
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
                     in {}. Start the previous version again, as the section \"Upgrade\" of \
                     docs/hosting.md says, and report this problem.",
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
            "Another Ritournelle server or command is already using {}. {}",
            folder.display(),
            advice::stop_the_other(advice::installation())
        ),
        Err(TryLockError::Error(error)) => Err(error).with_context(cannot),
    }
}

/// Copies a database into a new file, also while a server writes to it. The
/// file gets its name only once it is complete and on disk.
pub fn copy_database(source: &Path, target: &Path) -> Result<()> {
    refuse_existing(target)?;
    let partial = beside(target, TEMPORARY_END);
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

pub fn refuse_existing(target: &Path) -> Result<()> {
    // Not `exists`, which says no for a link that leads nowhere.
    if target.symlink_metadata().is_ok() {
        bail!(
            "{} already exists. Choose another file name.",
            target.display()
        );
    }
    Ok(())
}

/// Gives a finished copy its real name, once it is on disk.
pub fn publish(partial: &Path, target: &Path) -> Result<()> {
    sync(partial)?;
    // Renaming replaces a file, so look again: the copy may have taken long.
    refuse_existing(target)?;
    fs::rename(partial, target)?;
    sync_folder(folder_of(target));
    Ok(())
}

fn sync(file: &Path) -> io::Result<()> {
    OpenOptions::new().write(true).open(file)?.sync_all()
}

/// Makes new and removed names last through a power cut. Windows cannot open a
/// folder for this, and not every file system can sync one.
fn sync_folder(folder: &Path) {
    #[cfg(unix)]
    let _ = File::open(folder).and_then(|folder| folder.sync_all());
    #[cfg(not(unix))]
    let _ = folder;
}

/// The folder that a file is in.
pub fn folder_of(file: &Path) -> &Path {
    match file.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    }
}

/// Where a data folder keeps its database.
pub fn database_path(folder: &Path) -> PathBuf {
    folder.join(DATABASE)
}

/// Copies a database into a temporary file, also while a server writes to it.
/// Refuses one that is damaged.
pub fn snapshot(source: &Path, copy: &Temporary) -> Result<()> {
    vacuum(&open_sound(source)?, copy.path())
}

/// Why an operation on a database failed, when the data or its use is the
/// reason, and not the disk or a permission.
pub fn flaw_in(error: &anyhow::Error) -> Option<Flaw> {
    if let Some(refused) = error.downcast_ref::<Refused>() {
        return Some(refused.flaw);
    }
    let error = error.downcast_ref::<rusqlite::Error>()?;
    match error.sqlite_error_code() {
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => Some(Flaw::InUse),
        _ => flaw_of(error),
    }
}

/// Opens a database that is about to be copied, and refuses it unless all of it
/// reads well: a copy of damaged data can silently hold less than the data.
fn open_sound(database: &Path) -> Result<Connection> {
    check_files(database)?;
    // Damaged files stay as they are, to be copied byte for byte.
    let connection = connect_keeping_wal(database)?;
    check_content(&connection, database)?;
    Ok(connection)
}

/// Looks at the files before SQLite does: it takes a database that lost its
/// content for an empty one, and removes the `-wal` that still holds the data.
fn check_files(database: &Path) -> Result<()> {
    let cannot = || cannot_open(database);
    let start = first_bytes(database).with_context(cannot)?;
    let pending = |end| has_content(database, end);
    let sound = if start.is_empty() {
        !pending("-wal")
    } else if start != SQLITE_HEADER {
        if !SQLITE_HEADER.starts_with(&start) {
            bail!(refused(Flaw::Foreign, not_ours(database)));
        }
        false
    } else {
        // Longer than the header says loses nothing. A server that writes
        // changes can leave the file shorter for a moment: then `-wal` is
        // there, or the length is enough on a second look.
        let holds_all = || compare_length(database).map(Ordering::is_ge);
        holds_all().with_context(cannot)?
            || pending("-wal")
            || pending("-journal")
            || holds_all().with_context(cannot)?
    };
    if !sound {
        bail!(refused(Flaw::Damaged, damaged_data(database)));
    }
    Ok(())
}

/// Reads every page and row, and refuses a database that has anything wrong.
fn check_content(connection: &Connection, database: &Path) -> Result<()> {
    let checked = connection
        // Says what is wrong with a schema, which the check may not.
        .query_row("SELECT count(*) FROM sqlite_schema", [], |_| Ok(()))
        .and_then(|()| {
            connection.query_row("PRAGMA integrity_check", [], |row| row.get::<_, String>(0))
        });
    let damaged = || refused(Flaw::Damaged, damaged_data(database));
    match checked {
        Ok(result) if result == "ok" => Ok(()),
        Ok(_) => bail!(damaged()),
        // `Unknown` is SQLite's plain error, as for a format it does not know.
        Err(error)
            if flaw_of(&error).is_some()
                || error.sqlite_error_code() == Some(ErrorCode::Unknown) =>
        {
            Err(anyhow::Error::new(error).context(damaged()))
        }
        Err(error) => Err(error.into()),
    }
}

/// Whether a file that SQLite puts beside a database is there and holds data.
fn has_content(database: &Path, end: &str) -> bool {
    fs::metadata(beside(database, end)).is_ok_and(|metadata| metadata.len() > 0)
}

/// Opens a database so that closing does not fold a `-wal` that is already there
/// into it, or remove it.
fn connect_keeping_wal(database: &Path) -> Result<Connection> {
    let keep = has_content(database, "-wal");
    let connection = connect(database, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    keep_wal(&connection, keep)?;
    Ok(connection)
}

/// Whether closing the connection leaves `-wal` as it is.
fn keep_wal(connection: &Connection, keep: bool) -> Result<()> {
    connection.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, keep)?;
    Ok(())
}

/// The copy that a restore saved of what it replaced.
#[derive(Debug)]
pub struct Saved {
    pub copy: PathBuf,
    /// The names of all files of the copy: damaged data can be saved as several.
    pub files: Vec<String>,
    pub kind: Kind,
}

/// What a saved copy holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// The data, as a sound database.
    Data,
    /// The files of damaged data, byte for byte.
    Damaged,
    /// Files that were left beside a database that is gone.
    Leftovers,
}

/// Puts a checked database in place of the one in the folder, which the caller
/// has locked.
pub fn replace_database(folder: &Path, incoming: &Temporary) -> Result<Option<Saved>> {
    replace_database_with(folder, incoming, copy_bytes, |from, to| {
        fs::rename(from, to)
    })
}

/// The ways to copy and to rename are parameters so that tests can make them fail.
///
/// SQLite applies a `-wal` or `-journal` file to whatever database has the name
/// beside it, so none of the old data may be left once the new one has its name.
/// A crash, between any two steps, leaves this:
///
/// 1. The new file is synced: the old data, and a temporary file.
/// 2. The old data is checked, saved, and the copy synced: the same, and perhaps
///    the saved copy.
/// 3. SQLite folds `-wal` into the old database and removes it, in a way that a
///    crash cannot break: the old data, complete in one file or still with its
///    `-wal`.
/// 4. What is still beside it is removed, and that is synced: the old data,
///    complete in one file.
/// 5. The new file is renamed, which happens as a whole or not at all: the old
///    data, or the new data with nothing beside it.
///
/// Damaged data cannot be folded into one file, so step 3 is left out, and step
/// 2 has copied all its files. The same for files left beside a database that is
/// gone. A crash during step 4 may leave the damaged database without some of
/// them: they are in the saved copy, and restoring again puts the new data in
/// place.
fn replace_database_with(
    folder: &Path,
    incoming: &Temporary,
    copy: fn(&Path, &Path) -> io::Result<()>,
    rename: fn(&Path, &Path) -> io::Result<()>,
) -> Result<Option<Saved>> {
    let database = database_path(folder);
    let unchanged = || {
        format!(
            "Could not put the restored data in place, so the data is unchanged. Check the free \
             disk space and the permissions of {}, then restore again.",
            folder.display()
        )
    };
    sync(incoming.path()).with_context(unchanged)?;

    let leftovers = ["-wal", "-journal"]
        .iter()
        .any(|end| has_content(&database, end));
    let saved = if database.symlink_metadata().is_ok() {
        Some(save_present(folder, &database, copy, &unchanged)?)
    } else if leftovers {
        let saved = save_as_they_are(folder, &database, copy, Kind::Leftovers)
            .with_context(|| cannot_save(folder))?;
        Some(saved)
    } else {
        None
    };
    // From here on, a failure after damaged data was copied says where it is.
    let failed = || match &saved {
        Some(saved) if saved.kind != Kind::Data => format!(
            "Could not put the restored data in place. What was there is saved as it was in {}, \
             with any files beside it: `{}` names them all. Check the free disk space and the \
             permissions of {}, then restore again.",
            saved.copy.display(),
            advice::copies(advice::installation()),
            folder.display()
        ),
        _ => unchanged(),
    };

    for end in BESIDE {
        match fs::remove_file(beside(&database, end)) {
            Err(error) if error.kind() != ErrorKind::NotFound => {
                return Err(error).with_context(failed);
            }
            _ => {}
        }
    }
    sync_folder(folder);
    rename(incoming.path(), &database).with_context(failed)?;
    sync_folder(folder);
    Ok(saved)
}

/// Copies a file as it is into one that exists, and syncs it.
fn copy_bytes(source: &Path, target: &Path) -> io::Result<()> {
    let mut target = OpenOptions::new().write(true).open(target)?;
    io::copy(&mut File::open(source)?, &mut target)?;
    target.sync_all()
}

/// Saves the database that a restore is about to replace.
fn save_present(
    folder: &Path,
    database: &Path,
    copy: fn(&Path, &Path) -> io::Result<()>,
    unchanged: &dyn Fn() -> String,
) -> Result<Saved> {
    let in_use = || {
        format!(
            "Another program is using the data in {}, so nothing was replaced. Stop that \
             program, then restore again.",
            folder.display()
        )
    };
    match save_before_restore(folder, database) {
        Ok(saved) => {
            if let Err(error) = make_self_contained(database) {
                // The data is still there, so one more copy at each try would
                // only fill the disk.
                let _ = fs::remove_file(&saved);
                return Err(match flaw_in(&error) {
                    Some(Flaw::InUse) => error.context(in_use()),
                    _ => error.context(unchanged()),
                });
            }
            Ok(Saved {
                files: vec![file_name(&saved)],
                copy: saved,
                kind: Kind::Data,
            })
        }
        Err(error) => match flaw_in(&error) {
            Some(Flaw::Damaged | Flaw::Foreign) => {
                save_as_they_are(folder, database, copy, Kind::Damaged)
                    .with_context(|| cannot_save(folder))
            }
            Some(Flaw::InUse) => Err(error.context(in_use())),
            _ => Err(error.context(cannot_save(folder))),
        },
    }
}

fn cannot_save(folder: &Path) -> String {
    format!(
        "Could not save a copy of the data that is there, so nothing was replaced. Free some \
         disk space and check the permissions of {}, then restore again.",
        folder.display()
    )
}

fn save_before_restore(folder: &Path, database: &Path) -> Result<PathBuf> {
    let target = safety_copy_path(folder, "before-restore")?;
    let copy = Temporary::new(folder, "restore")?;
    snapshot(database, &copy)?;
    publish(copy.path(), &target)?;
    Ok(target)
}

/// Copies a database that cannot be copied as one, with the files beside it,
/// byte for byte. Each gets its name once all of them are copied. The copy it
/// gives is that of the database, or of the `-wal` when there is no database.
fn save_as_they_are(
    folder: &Path,
    database: &Path,
    copy: fn(&Path, &Path) -> io::Result<()>,
    kind: Kind,
) -> Result<Saved> {
    let target = safety_copy_path(folder, "before-restore")?;
    let mut name = target.file_stem().unwrap_or_default().to_owned();
    name.push("-damaged.sqlite");
    let target = target.with_file_name(name);

    let mut copies = Vec::new();
    // The database last: its copy is there only when the others are.
    for end in ["-shm", "-journal", "-wal", ""] {
        let source = beside(database, end);
        if source.symlink_metadata().is_err() {
            continue;
        }
        let temporary = Temporary::new(folder, "restore")?;
        copy(&source, temporary.path())?;
        copies.push((temporary, beside(&target, end)));
    }
    for (temporary, name) in &copies {
        publish(temporary.path(), name)?;
    }
    // The database's first.
    let files = copies
        .iter()
        .rev()
        .map(|(_, name)| file_name(name))
        .collect();
    Ok(Saved {
        copy: copies.pop().map_or(target, |(_, name)| name),
        files,
        kind,
    })
}

/// The last part of a path that this program made.
fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Folds what is beside a database into it. SQLite refuses while another
/// program has it open. A server sets its own journal mode again when it starts.
fn make_self_contained(database: &Path) -> Result<()> {
    let connection = connect(database, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    let mode: String =
        connection.pragma_update_and_check(None, "journal_mode", "DELETE", |row| row.get(0))?;
    ensure!(
        mode == "delete",
        refused(
            Flaw::InUse,
            format!("another program is using {}", database.display())
        )
    );
    connection.close().map_err(|(_, error)| error)?;
    Ok(())
}

/// Refuses a file that is not ours, is damaged, or comes from a newer version.
pub fn check_database(file: &Path) -> Result<()> {
    if first_bytes(file).with_context(|| cannot_open(file))? != SQLITE_HEADER {
        bail!(refused(Flaw::Foreign, not_ours(file)));
    }
    let damaged = || format!("{} is damaged. Use another copy.", file.display());
    // Exactly: a copy has nothing to add to what its header says.
    if compare_length(file).with_context(|| cannot_open(file))? != Ordering::Equal {
        bail!(refused(Flaw::Damaged, damaged()));
    }
    let connection =
        connect(file, OpenFlags::SQLITE_OPEN_READ_ONLY).with_context(|| cannot_open(file))?;
    if upgrades_done(&connection, file, STEPS.len())? == 0 {
        bail!(refused(Flaw::Foreign, not_ours(file)));
    }
    let result: String = connection
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .with_context(|| refused(Flaw::Damaged, damaged()))?;
    if result != "ok" {
        bail!(refused(Flaw::Damaged, damaged()));
    }
    Ok(())
}

fn damaged_data(database: &Path) -> String {
    format!(
        "{} is damaged, so nothing was changed. Keep your earlier backups. To go back to one, {}.",
        database.display(),
        advice::restore_over_the_data(advice::installation())
    )
}

fn refused(flaw: Flaw, message: String) -> Refused {
    Refused { flaw, message }
}

/// The length of a database file, compared with what its own header gives.
/// SQLite does not always notice that the end is missing.
fn compare_length(file: &Path) -> io::Result<Ordering> {
    let mut source = File::open(file)?;
    let length = source.metadata()?.len();
    let mut header = [0; 100];
    if length < header.len() as u64 {
        return Ok(Ordering::Less);
    }
    source.read_exact(&mut header)?;
    let page = match u16::from_be_bytes([header[16], header[17]]) {
        1 => 65536,
        size => u64::from(size),
    };
    let pages = u32::from_be_bytes([header[28], header[29], header[30], header[31]]);
    // The number of pages is up to date only when these two counters agree.
    let counted = header[24..28] == header[92..96];
    Ok(if page == 0 {
        Ordering::Less
    } else if counted {
        length.cmp(&(page * u64::from(pages)))
    } else if length % page == 0 {
        Ordering::Equal
    } else {
        // Ends within a page.
        Ordering::Less
    })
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
                let flaw = flaw_of(&error);
                let error = anyhow::Error::new(error);
                match flaw {
                    Some(flaw) => error.context(refused(flaw, message)),
                    None => error.context(message),
                }
            })
    };
    let id = number("PRAGMA application_id")?;
    let version = number("PRAGMA user_version")?;
    let empty = id == 0 && version == 0 && number("SELECT count(*) FROM sqlite_schema")? == 0;
    if id != APPLICATION_ID && !empty {
        bail!(refused(Flaw::Foreign, not_ours(file)));
    }
    match usize::try_from(version) {
        Ok(done) if done <= known => Ok(done),
        _ => bail!(refused(
            Flaw::Newer,
            format!(
                "{} was written by a newer version of Ritournelle. Start that version, or a later \
                 one.",
                file.display()
            )
        )),
    }
}

fn flaw_of(error: &rusqlite::Error) -> Option<Flaw> {
    match error.sqlite_error_code() {
        Some(ErrorCode::NotADatabase) => Some(Flaw::Foreign),
        Some(ErrorCode::DatabaseCorrupt) => Some(Flaw::Damaged),
        _ => None,
    }
}

/// What to tell the owner when a database cannot be read. Calling our own data
/// foreign could make them move or delete it, so only SQLite's word counts.
fn read_failure(file: &Path, error: &rusqlite::Error) -> String {
    match error.sqlite_error_code() {
        Some(ErrorCode::NotADatabase) => not_ours(file),
        Some(ErrorCode::DatabaseCorrupt) => damaged_data(file),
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
    connection.busy_timeout(BUSY_TIMEOUT)?;
    Ok(connection)
}

fn configure(connection: &Connection) -> Result<()> {
    connection.pragma_update(None, "journal_mode", "WAL")?;
    connection.pragma_update(None, "synchronous", "NORMAL")?;
    connection.pragma_update(None, "foreign_keys", true)?;
    connection.pragma_update(None, "secure_delete", true)?;
    Ok(())
}

/// For the copy before an upgrade, whose source is checked when it is opened.
fn vacuum_into(source: &Path, target: &Path) -> Result<()> {
    vacuum(&connect(source, OpenFlags::SQLITE_OPEN_READ_WRITE)?, target)
}

fn vacuum(source: &Connection, target: &Path) -> Result<()> {
    let target = target.to_str().context("the file name is not valid text")?;
    source.execute("VACUUM INTO ?1", [target])?;
    Ok(())
}

/// Creates the folder for its owner only. One that exists is left as it is: it
/// may hold more than our data.
pub fn create_folder(folder: &Path) -> io::Result<()> {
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

/// What tests of other modules need to do to a database, which takes SQL.
#[cfg(test)]
pub mod test_data {
    use super::*;

    fn open(file: &Path) -> Connection {
        connect(file, OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap()
    }

    /// Stores one text twice, far apart in the file, in one transaction: a copy
    /// that is not consistent can hold two different ones.
    pub fn write_pair(folder: &Path, value: &str) {
        let mut connection = open(&folder.join(DATABASE));
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        transaction
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS first (value TEXT);
                 CREATE TABLE IF NOT EXISTS filler (value BLOB);
                 CREATE TABLE IF NOT EXISTS second (value TEXT);
                 INSERT INTO filler SELECT zeroblob(500000)
                     WHERE NOT EXISTS (SELECT 1 FROM filler);
                 DELETE FROM first;
                 DELETE FROM second;",
            )
            .unwrap();
        for table in ["first", "second"] {
            let insert = format!("INSERT INTO {table} VALUES (?1)");
            transaction.execute(&insert, [value]).unwrap();
        }
        transaction.commit().unwrap();
    }

    pub fn read_pair(folder: &Path) -> (String, String) {
        open(&folder.join(DATABASE))
            .query_row(
                "SELECT first.value, second.value FROM first, second",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap()
    }

    /// Keeps the data open, as another program might, until dropped.
    pub fn hold_open(folder: &Path) -> Connection {
        let connection = open(&folder.join(DATABASE));
        connection
            .query_row("SELECT id FROM server", [], |_| Ok(()))
            .unwrap();
        connection
    }

    /// A table of a thousand rows, over many pages and without a second index.
    pub fn many_rows(folder: &Path) {
        open(&folder.join(DATABASE))
            .execute_batch(
                "CREATE TABLE entry (id INTEGER PRIMARY KEY, text TEXT) STRICT;
                 WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 1000)
                 INSERT INTO entry SELECT i, printf('%.200c', 'x') FROM n;",
            )
            .unwrap();
    }

    /// Halves the number of rows that one page says it holds: SQLite still
    /// reads the table, and silently misses the others.
    pub fn halve_a_page(folder: &Path) {
        let file = folder.join(DATABASE);
        let mut content = fs::read(&file).unwrap();
        let size = usize::from(u16::from_be_bytes([content[16], content[17]]));
        let cells =
            |content: &[u8], at: usize| u16::from_be_bytes([content[at + 3], content[at + 4]]);
        // A leaf of a table begins with 13.
        let at = (1..content.len() / size)
            .map(|page| page * size)
            .find(|&at| content[at] == 13 && cells(&content, at) >= 4)
            .unwrap();
        let half = cells(&content, at) / 2;
        content[at + 3..at + 5].copy_from_slice(&half.to_be_bytes());
        fs::write(&file, content).unwrap();
    }

    /// Lets no other connection read the data, until dropped.
    pub fn lock_out(folder: &Path) -> Connection {
        let connection = open(&folder.join(DATABASE));
        connection
            .execute_batch("PRAGMA locking_mode = EXCLUSIVE; BEGIN EXCLUSIVE;")
            .unwrap();
        connection
    }

    /// Makes the data look written by a version that is yet to come.
    pub fn from_a_newer_version(file: &Path) {
        open(file).pragma_update(None, "user_version", 99).unwrap();
    }

    pub fn version(file: &Path) -> i64 {
        open(file)
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap()
    }

    /// A database of some other program.
    pub fn foreign_database(file: &Path) {
        let connection = Connection::open(file).unwrap();
        connection.execute_batch("CREATE TABLE other (x)").unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::{A, ADA, Device};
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
    fn an_empty_server_from_the_first_version_is_upgraded() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        drop(open_with(folder, &one_step()).unwrap());
        database(folder)
            .execute("UPDATE server SET created_at = 7", [])
            .unwrap();

        let storage = Storage::open(folder).unwrap();

        assert!(storage.is_well());
        assert_eq!(version(&folder.join(DATABASE)), STEPS.len() as i64);
        let kept = number(&database(folder), "SELECT created_at FROM server");
        assert_eq!(kept, 7);
        let copies = safety_copies(folder);
        assert_eq!(copies.len(), 1, "{copies:?}");
        assert!(copies[0].starts_with("before-upgrade-1-"), "{copies:?}");
    }

    #[test]
    fn a_backup_from_the_first_version_can_be_restored() {
        let first = tempfile::tempdir().unwrap();
        drop(open_with(first.path(), &one_step()).unwrap());
        database(first.path())
            .execute("UPDATE server SET created_at = 7", [])
            .unwrap();
        let mut backup = Vec::new();
        crate::backup::create(first.path(), &mut backup, None).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();

        crate::backup::restore(folder, &mut &backup[..], None, false).unwrap();
        drop(Storage::open(folder).unwrap());

        assert_eq!(version(&folder.join(DATABASE)), STEPS.len() as i64);
        let kept = number(&database(folder), "SELECT created_at FROM server");
        assert_eq!(kept, 7);
    }

    #[test]
    fn data_of_the_second_version_is_upgraded() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        drop(open_with(folder, &STEPS[..2]).unwrap());
        // All that such a server can hold: nobody could sign in.
        database(folder)
            .execute("UPDATE server SET created_at = 7", [])
            .unwrap();

        let storage = Storage::open(folder).unwrap();

        // The new tables take a household.
        Device::founds(&storage, A, ADA, "ada");
        assert_eq!(storage.everything_stored(None).len(), 5);
        assert_eq!(version(&folder.join(DATABASE)), STEPS.len() as i64);
        let kept = number(&database(folder), "SELECT created_at FROM server");
        assert_eq!(kept, 7);
        let copies = safety_copies(folder);
        assert_eq!(copies.len(), 1, "{copies:?}");
        assert!(copies[0].starts_with("before-upgrade-2-"), "{copies:?}");
    }

    /// No server has a member before the third step, but if one had, it would
    /// lose nothing.
    #[test]
    fn the_third_step_deletes_no_member() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        drop(open_with(folder, &STEPS[..2]).unwrap());
        database(folder)
            .execute_batch(
                "INSERT INTO household VALUES (x'01010101010101010101010101010101', 0);
                 INSERT INTO member SELECT id, id, NULL, 0 FROM household;",
            )
            .unwrap();

        let error = message(open_with(folder, STEPS));

        assert!(error.contains("nothing was changed"), "{error}");
        assert_eq!(version(&folder.join(DATABASE)), 2);
        let members = number(&database(folder), "SELECT count(*) FROM member");
        assert_eq!(members, 1);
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
        assert!(error.contains("\"Upgrade\" of docs/hosting.md"), "{error}");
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

    #[test]
    fn a_cut_database_does_not_pass_the_check() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        drop(Storage::open(folder).unwrap());
        let whole = fs::read(folder.join(DATABASE)).unwrap();
        check_database(&folder.join(DATABASE)).unwrap();
        let cut = folder.join("cut.sqlite");

        // Cuts in the last page too, where SQLite alone does not always look.
        for length in [whole.len() - 1, whole.len() - 4096, whole.len() / 2, 20] {
            fs::write(&cut, &whole[..length]).unwrap();

            let error = check_database(&cut).unwrap_err().to_string();

            assert!(error.contains("damaged"), "{length}: {error}");
        }
    }

    #[test]
    fn temporary_files_have_names_of_their_own() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();

        let first = Temporary::new(folder, "backup").unwrap();
        let second = Temporary::new(folder, "backup").unwrap();

        assert_ne!(first.path(), second.path());
        let names = files(folder);
        assert_eq!(names.len(), 2);
        for name in names {
            assert!(
                name.starts_with("backup-") && name.ends_with(".partial"),
                "{name}"
            );
        }
        drop((first, second));
        assert_eq!(files(folder), Vec::<String>::new());
    }

    /// Writes a file and dates it this many hours back.
    fn aged(folder: &Path, name: &str, hours: u64) {
        let file = File::create(folder.join(name)).unwrap();
        let then = SystemTime::now() - Duration::from_secs(hours * 3600);
        file.set_modified(then).unwrap();
    }

    #[test]
    fn only_old_leftovers_of_a_crash_are_removed() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let old = [
            "backup-0123456789abcdef.partial",
            "restore-0123456789abcdef.partial",
            "restore-0123456789abcdef.partial-wal",
            "restore-0123456789abcdef.partial-shm",
            "restore-0123456789abcdef.partial-journal",
        ];
        let kept = [
            // Not ours, though close: the folder of a backup may hold anything.
            "backup-holidays.partial",
            "backup-0123456789abcdef.partial.txt",
            "movie.partial",
            "ritournelle.sqlite",
        ];
        for name in old.iter().chain(&kept) {
            aged(folder, name, 25);
        }
        aged(folder, "backup-fedcba9876543210.partial", 23);

        remove_stale_temporaries(folder);

        let mut expected = kept.to_vec();
        expected.push("backup-fedcba9876543210.partial");
        expected.sort_unstable();
        assert_eq!(files(folder), expected);
    }

    #[test]
    fn a_starting_server_removes_old_leftovers() {
        let folder = tempfile::tempdir().unwrap();
        aged(folder.path(), "restore-0123456789abcdef.partial", 25);

        drop(Storage::open(folder.path()).unwrap());

        assert_eq!(files(folder.path()), ["ritournelle.lock", DATABASE]);
    }

    /// What it leaves holds the data of a backup, no longer protected.
    #[test]
    fn a_starting_server_removes_an_interrupted_restore_however_young() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        for end in ["", "-wal", "-shm", "-journal"] {
            let name = format!("restore-0123456789abcdef.partial{end}");
            fs::write(folder.join(name), "x").unwrap();
        }
        // A backup is made without the lock, so one may still be writing it.
        let kept = [
            "backup-0123456789abcdef.partial",
            "restore-holidays.partial",
        ];
        for name in kept {
            fs::write(folder.join(name), "x").unwrap();
        }

        drop(Storage::open(folder).unwrap());

        let mut expected = kept.to_vec();
        expected.extend(["ritournelle.lock", DATABASE]);
        expected.sort_unstable();
        assert_eq!(files(folder), expected);
    }

    #[test]
    fn data_stays_when_the_restored_file_cannot_be_put_in_place() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        drop(Storage::open(folder).unwrap());
        test_data::write_pair(folder, "kept");
        let incoming = Temporary::new(folder, "restore").unwrap();
        fs::copy(folder.join(DATABASE), incoming.path()).unwrap();

        let error = replace_database_with(folder, &incoming, copy_bytes, |_, _| {
            Err(io::Error::other("the disk says no"))
        })
        .unwrap_err();

        let error = format!("{error:#}");
        assert!(error.contains("unchanged"), "{error}");
        assert!(error.contains("the disk says no"), "{error}");
        drop(Storage::open(folder).unwrap());
        assert_eq!(test_data::read_pair(folder).0, "kept");
    }

    #[test]
    fn damaged_data_stays_when_its_files_cannot_be_copied() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        fs::write(folder.join(DATABASE), "damaged beyond reading").unwrap();
        fs::write(folder.join(format!("{DATABASE}-wal")), "a log").unwrap();
        let incoming = Temporary::new(folder, "restore").unwrap();
        let before = files(folder);

        // The first file is copied, the second one fails.
        let error = replace_database_with(
            folder,
            &incoming,
            |from, to| {
                if from.to_str().unwrap().ends_with("-wal") {
                    return Err(io::Error::from(ErrorKind::StorageFull));
                }
                copy_bytes(from, to)
            },
            |from, to| fs::rename(from, to),
        )
        .unwrap_err();

        let error = format!("{error:#}");
        assert!(error.contains("nothing was replaced"), "{error}");
        // SQLite makes its index, `-shm`, anew for whoever reads the data.
        let mut after = files(folder);
        after.retain(|name| !name.ends_with("-shm"));
        assert_eq!(after, before);
        let kept = |name: &str| fs::read_to_string(folder.join(name)).unwrap();
        assert_eq!(kept(DATABASE), "damaged beyond reading");
        assert_eq!(kept(&format!("{DATABASE}-wal")), "a log");
    }

    #[test]
    fn a_starting_server_removes_unfinished_safety_copies() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let unfinished = [
            "before-upgrade-1-20261227T000000.000Z.sqlite.partial",
            "before-upgrade-1-20261227T000000.000Z.sqlite.partial-journal",
            "before-restore-20261227T000000.000Z.sqlite.partial",
        ];
        let kept = [
            "before-restore-20261227T000000.000Z-damaged.sqlite",
            "before-restore-20261227T000000.000Z-damaged.sqlite-wal",
            "before-upgrade-1-20261227T000000.000Z.sqlite",
            "movie.partial",
        ];
        // Just made: with the folder locked, nobody can still be writing them.
        for name in unfinished.iter().chain(&kept) {
            fs::write(folder.join(name), "x").unwrap();
        }

        drop(Storage::open(folder).unwrap());

        let mut expected = kept.to_vec();
        expected.extend(["ritournelle.lock", DATABASE]);
        expected.sort_unstable();
        assert_eq!(files(folder), expected);
    }

    /// Every file of the folder but the lock and the index, with its content.
    fn contents(folder: &Path) -> Vec<(String, Vec<u8>)> {
        files(folder)
            .into_iter()
            .filter(|name| name != LOCK && !name.ends_with("-shm"))
            .map(|name| {
                let content = fs::read(folder.join(&name)).unwrap();
                (name, content)
            })
            .collect()
    }

    #[test]
    fn damaged_data_is_not_upgraded() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        drop(open_with(folder, &one_step()).unwrap());
        test_data::many_rows(folder);
        test_data::halve_a_page(folder);
        let before = contents(folder);

        let error = message(open_with(folder, &two_steps()));

        assert!(error.contains("damaged"), "{error}");
        assert!(error.contains("restore --replace"), "{error}");
        assert_eq!(contents(folder), before);
    }

    /// SQLite takes an emptied database for a new one, and removes its `-wal`.
    #[test]
    fn a_server_does_not_start_over_a_database_that_lost_its_content() {
        for left in [Some(0), Some(1), None] {
            let folder = tempfile::tempdir().unwrap();
            let folder = folder.path();
            // With `None`, the database is gone altogether.
            if let Some(length) = left {
                fs::write(folder.join(DATABASE), &SQLITE_HEADER[..length]).unwrap();
            }
            fs::write(folder.join(format!("{DATABASE}-wal")), "the data").unwrap();

            let error = message(Storage::open(folder));

            assert!(error.contains("damaged"), "{left:?}: {error}");
            let wal = fs::read_to_string(folder.join(format!("{DATABASE}-wal"))).unwrap();
            assert_eq!(wal, "the data", "{left:?}");
        }
    }

    #[test]
    fn a_failure_after_damaged_data_was_saved_names_the_copy() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        fs::write(folder.join(DATABASE), "damaged beyond reading").unwrap();
        let incoming = Temporary::new(folder, "restore").unwrap();

        let error = replace_database_with(folder, &incoming, copy_bytes, |_, _| {
            Err(io::Error::other("the disk says no"))
        })
        .unwrap_err();

        let error = format!("{error:#}");
        let copy = &safety_copies(folder)[0];
        assert!(copy.ends_with("-damaged.sqlite"), "{copy}");
        assert!(error.contains(copy.as_str()), "{error}");
    }
}
