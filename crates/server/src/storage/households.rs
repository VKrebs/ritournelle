//! Households, their members, accounts and invitations.

use std::fmt;
use std::time::Duration;

use ritournelle_core::{Action, Id, Person, Refusal, Role, may};
use rusqlite::{Connection, Transaction, TransactionBehavior};
use tracing::warn;

use super::{BUSY_TIMEOUT, Storage};

/// Who asks, as their session says.
#[derive(Clone, Copy, Debug)]
pub struct Caller {
    pub household: Id,
    pub member: Id,
}

/// An invitation that is still open.
#[derive(Debug, PartialEq, Eq)]
pub struct Invitation {
    pub id: Id,
    /// The member without a login that it is for, or none for a new person.
    pub member: Option<Id>,
    pub expires_at: i64,
}

/// Why nothing was read or changed.
#[derive(Debug)]
pub enum Denied {
    Refused(Refusal),
    NotFound,
    Failed(anyhow::Error),
}

impl From<rusqlite::Error> for Denied {
    fn from(error: rusqlite::Error) -> Self {
        Self::Failed(error.into())
    }
}

impl From<Refusal> for Denied {
    /// Someone who is not there is answered as something that does not exist.
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::NotAMember | Refusal::UnknownMember => Self::NotFound,
            other => Self::Refused(other),
        }
    }
}

/// The kind of a failure, for the log: never its message, which may hold data.
pub fn kind_of(failure: &anyhow::Error) -> impl fmt::Debug + use<> {
    failure
        .downcast_ref::<rusqlite::Error>()
        .and_then(rusqlite::Error::sqlite_error_code)
}

// Each function reads who the members are, asks `may` and writes in one
// transaction, so that nothing changes between the question and the change.
impl Storage {
    /// The members, by identifier: an order that stays, and that tells nothing
    /// about when they joined or what they are called.
    pub fn members(&self, caller: &Caller) -> Result<Vec<Person>, Denied> {
        let connection = self.connection();
        let members = members_of(&connection, caller.household)?;
        // Every member may see who else is one.
        if !members.iter().any(|person| person.id == caller.member) {
            return Err(Denied::NotFound);
        }
        Ok(members)
    }

    pub fn change_role(&self, caller: &Caller, of: Id, to: Role) -> Result<(), Denied> {
        let mut connection = self.connection();
        let transaction = allowed_to_write(&mut connection, caller, Action::ChangeRole { of, to })?;
        transaction.execute(
            "UPDATE member SET manager = ?3 WHERE household_id = ?1 AND id = ?2",
            (
                caller.household.as_bytes(),
                of.as_bytes(),
                to == Role::Manager,
            ),
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// Deletes the member, their account, and the invitations that they created
    /// or that are for them.
    pub fn remove_member(&self, caller: &Caller, of: Id) -> Result<(), Denied> {
        let mut connection = self.connection();
        let transaction = allowed_to_write(&mut connection, caller, Action::Remove { of })?;
        let member = (caller.household.as_bytes(), of.as_bytes());
        transaction.execute(
            "DELETE FROM invitation
             WHERE household_id = ?1 AND (invited_by = ?2 OR member_id = ?2)",
            member,
        )?;
        let account: Option<[u8; 16]> = transaction.query_row(
            "DELETE FROM member WHERE household_id = ?1 AND id = ?2 RETURNING account_id",
            member,
            |row| row.get(0),
        )?;
        transaction.execute("DELETE FROM account WHERE id = ?1", [account])?;
        transaction.commit()?;
        empty_wal(&connection);
        Ok(())
    }

    /// Those that are still open at `now`, by identifier.
    pub fn invitations(&self, caller: &Caller, now: i64) -> Result<Vec<Invitation>, Denied> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        allowed(&transaction, caller, Action::SeeInvitations)?;
        let invitations = transaction
            .prepare(
                "SELECT id, member_id, expires_at FROM invitation
                 WHERE household_id = ?1 AND expires_at > ?2 ORDER BY id",
            )?
            .query_map((caller.household.as_bytes(), now), |row| {
                Ok(Invitation {
                    id: Id::from_bytes(row.get(0)?),
                    member: row.get::<_, Option<_>>(1)?.map(Id::from_bytes),
                    expires_at: row.get(2)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(invitations)
    }

    /// An invitation that has expired at `now` is not there any more.
    pub fn cancel_invitation(&self, caller: &Caller, id: Id, now: i64) -> Result<(), Denied> {
        let mut connection = self.connection();
        let transaction = allowed_to_write(&mut connection, caller, Action::CancelInvitation)?;
        let cancelled = transaction.execute(
            "DELETE FROM invitation
             WHERE household_id = ?1 AND id = ?2 AND expires_at > ?3",
            (caller.household.as_bytes(), id.as_bytes(), now),
        )?;
        if cancelled == 0 {
            return Err(Denied::NotFound);
        }
        transaction.commit()?;
        Ok(())
    }

    /// For the start of a server: deletes what has expired, and finishes what a
    /// removal could not. A server that cannot do so starts all the same.
    pub(super) fn clear_the_past(&self) {
        let connection = self.connection();
        let deleted =
            connection.execute("DELETE FROM invitation WHERE expires_at <= unixepoch()", []);
        if let Err(failure) = deleted {
            // Only the kind of the failure: its message may hold data.
            let kind = failure.sqlite_error_code();
            warn!(
                "Could not delete the expired invitations ({kind:?}). They are never shown, \
                 and the next start tries again. Check the free disk space."
            );
        }
        empty_wal(&connection);
    }
}

/// Opens a transaction that no other change can come between, and asks `may` in
/// it. One step, so that nobody writes after asking outside the transaction.
fn allowed_to_write<'a>(
    connection: &'a mut Connection,
    caller: &Caller,
    action: Action,
) -> Result<Transaction<'a>, Denied> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    allowed(&transaction, caller, action)?;
    Ok(transaction)
}

/// Asks `may`, with the members and the role of the caller as stored.
fn allowed(connection: &Connection, caller: &Caller, action: Action) -> Result<(), Denied> {
    let members = members_of(connection, caller.household)?;
    may(caller.member, &action, &members)?;
    Ok(())
}

fn members_of(connection: &Connection, household: Id) -> rusqlite::Result<Vec<Person>> {
    connection
        .prepare(
            "SELECT id, manager, account_id IS NOT NULL FROM member
             WHERE household_id = ?1 ORDER BY id",
        )?
        .query_map([household.as_bytes()], |row| {
            Ok(Person {
                id: Id::from_bytes(row.get(0)?),
                role: if row.get(1)? {
                    Role::Manager
                } else {
                    Role::Member
                },
                login: row.get(2)?,
            })
        })?
        .collect()
}

/// Moves what is in `-wal` into the database and empties it, so that what was
/// deleted is in neither.
fn empty_wal(connection: &Connection) {
    // Without waiting: a backup that is reading would hold up every request.
    // What was deleted stays deleted, and the next start does this again.
    let emptied = connection.busy_timeout(Duration::ZERO).and_then(|()| {
        connection.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
            Ok(row.get::<_, i64>(0)? == 0)
        })
    });
    let restored = connection.busy_timeout(BUSY_TIMEOUT);
    if !matches!((emptied, restored), (Ok(true), Ok(()))) {
        warn!(
            "Deleted data may still be in the data folder until the next start: it could not be \
             cleared now, as while a backup is being made."
        );
    }
}

/// A household as a test wants it to be stored.
#[cfg(test)]
pub struct TestHousehold {
    pub id: Id,
    pub members: Vec<TestMember>,
    pub invitations: Vec<TestInvitation>,
}

#[cfg(test)]
pub struct TestMember {
    pub id: Id,
    pub role: Role,
    /// With one, they have an account to sign in with.
    pub user_name: Option<&'static str>,
}

#[cfg(test)]
impl TestMember {
    pub fn manager(id: Id, user_name: &'static str) -> Self {
        Self {
            id,
            role: Role::Manager,
            user_name: Some(user_name),
        }
    }

    pub fn member(id: Id, user_name: &'static str) -> Self {
        Self {
            id,
            role: Role::Member,
            user_name: Some(user_name),
        }
    }

    pub fn without_login(id: Id) -> Self {
        Self {
            id,
            role: Role::Member,
            user_name: None,
        }
    }
}

#[cfg(test)]
pub struct TestInvitation {
    pub id: Id,
    /// The member that it is for, or none for a new person.
    pub member: Option<Id>,
    pub invited_by: Id,
    pub expires_at: i64,
}

#[cfg(test)]
impl Storage {
    /// Makes every question about a household fail, for tests of what happens
    /// then.
    pub fn break_households(&self) {
        let rename = "ALTER TABLE member RENAME TO gone";
        self.hold_database().execute_batch(rename).unwrap();
    }

    /// Writes a household as it is described, without asking who may.
    pub fn add_test_household(&self, household: TestHousehold) {
        let mut connection = self.hold_database();
        let transaction = connection.transaction().unwrap();
        let home = household.id.as_bytes();
        transaction
            .execute("INSERT INTO household VALUES (?1, unixepoch())", [home])
            .unwrap();
        for member in household.members {
            let account: Option<Vec<u8>> = member.user_name.map(|user_name| {
                transaction
                    .query_row(
                        "INSERT INTO account VALUES (randomblob(16), ?1, unixepoch())
                         RETURNING id",
                        [user_name],
                        |row| row.get(0),
                    )
                    .unwrap()
            });
            transaction
                .execute(
                    "INSERT INTO member VALUES (?1, ?2, ?3, ?4)",
                    (
                        home,
                        member.id.as_bytes(),
                        account,
                        member.role == Role::Manager,
                    ),
                )
                .unwrap();
        }
        for invitation in household.invitations {
            transaction
                .execute(
                    "INSERT INTO invitation
                     VALUES (?1, ?2, ?3, ?4, randomblob(32), unixepoch(), ?5)",
                    (
                        home,
                        invitation.id.as_bytes(),
                        invitation.member.map(|member| *member.as_bytes()),
                        invitation.invited_by.as_bytes(),
                        invitation.expires_at,
                    ),
                )
                .unwrap();
        }
        transaction.commit().unwrap();
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Barrier, Mutex};

    use rusqlite::OpenFlags;

    use super::*;

    const ADA: u8 = 1;
    const SAM: u8 = 2;
    const KIM: u8 = 3;
    /// Far enough ahead for an invitation that stays open.
    const LATER: i64 = 4_000_000_000;

    fn id(n: u8) -> Id {
        Id::from_bytes([n; 16])
    }

    fn caller(household: u8, member: u8) -> Caller {
        Caller {
            household: id(household),
            member: id(member),
        }
    }

    fn invitation(n: u8, member: Option<u8>, invited_by: u8, expires_at: i64) -> TestInvitation {
        TestInvitation {
            id: id(n),
            member: member.map(id),
            invited_by: id(invited_by),
            expires_at,
        }
    }

    /// A server with household 100: Ada who manages it, Sam, and Kim without a
    /// login, with one open invitation for a new person.
    fn home() -> (tempfile::TempDir, Storage) {
        let folder = tempfile::tempdir().unwrap();
        let storage = Storage::open(folder.path()).unwrap();
        storage.add_test_household(TestHousehold {
            id: id(100),
            members: vec![
                TestMember::manager(id(ADA), "ada"),
                TestMember::member(id(SAM), "sam"),
                TestMember::without_login(id(KIM)),
            ],
            invitations: vec![invitation(11, None, ADA, LATER)],
        });
        (folder, storage)
    }

    fn roles(storage: &Storage, caller: &Caller) -> Vec<(Id, Role, bool)> {
        let members = storage.members(caller).unwrap();
        members
            .iter()
            .map(|person| (person.id, person.role, person.login))
            .collect()
    }

    fn open_invitations(storage: &Storage, caller: &Caller) -> Vec<Id> {
        let invitations = storage.invitations(caller, 0).unwrap();
        invitations.iter().map(|invitation| invitation.id).collect()
    }

    /// The rows that a query gives, each as one text.
    fn rows(storage: &Storage, query: &str) -> Vec<String> {
        let connection = storage.hold_database();
        let mut statement = connection.prepare(query).unwrap();
        statement
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    /// Everything that is stored about one household.
    fn everything_of(storage: &Storage, household: u8) -> Vec<String> {
        let household = id(household).to_string().to_uppercase();
        let mut found = rows(
            storage,
            &format!(
                "SELECT concat_ws(' ', hex(member.id), manager, hex(account.id), user_name)
                 FROM member LEFT JOIN account ON account.id = account_id
                 WHERE hex(household_id) = '{household}' ORDER BY member.id"
            ),
        );
        found.extend(rows(
            storage,
            &format!(
                "SELECT concat_ws(' ', hex(id), hex(member_id), hex(invited_by), expires_at)
                 FROM invitation WHERE hex(household_id) = '{household}' ORDER BY id"
            ),
        ));
        found
    }

    #[test]
    fn members_are_listed_by_identifier_with_their_roles() {
        let (_folder, storage) = home();

        assert_eq!(
            roles(&storage, &caller(100, SAM)),
            [
                (id(ADA), Role::Manager, true),
                (id(SAM), Role::Member, true),
                (id(KIM), Role::Member, false),
            ]
        );
    }

    #[test]
    fn the_role_of_the_caller_is_the_stored_one() {
        let (_folder, storage) = home();
        let (ada, sam) = (caller(100, ADA), caller(100, SAM));

        storage.change_role(&ada, id(SAM), Role::Manager).unwrap();
        storage.change_role(&sam, id(ADA), Role::Member).unwrap();
        let refused = storage.change_role(&ada, id(SAM), Role::Member);

        assert!(
            matches!(refused, Err(Denied::Refused(Refusal::NotAManager))),
            "{refused:?}"
        );
        assert_eq!(
            roles(&storage, &ada)[..2],
            [
                (id(ADA), Role::Member, true),
                (id(SAM), Role::Manager, true)
            ]
        );
    }

    #[test]
    fn a_manager_has_an_account() {
        let (_folder, storage) = home();

        let changed = storage
            .hold_database()
            .execute("UPDATE member SET manager = 1 WHERE account_id IS NULL", []);

        let error = changed.unwrap_err().to_string();
        assert!(error.contains("CHECK constraint failed"), "{error}");
    }

    #[test]
    fn a_member_cannot_be_linked_to_another_household() {
        let (_folder, storage) = home();
        storage.add_test_household(TestHousehold {
            id: id(200),
            members: vec![TestMember::manager(id(4), "bo")],
            invitations: vec![],
        });
        let (mine, theirs, outsider) = (id(100), id(200), id(4));
        let insert = |household: Id, member: Option<Id>, by: Id| {
            storage.hold_database().execute(
                "INSERT INTO invitation VALUES (?1, randomblob(16), ?2, ?3, randomblob(32), 0, 0)",
                (
                    household.as_bytes(),
                    member.map(|member| *member.as_bytes()),
                    by.as_bytes(),
                ),
            )
        };

        let refused = [
            insert(mine, Some(outsider), id(ADA)),
            insert(mine, None, outsider),
            insert(theirs, Some(id(KIM)), outsider),
            // An account is of one member only.
            storage.hold_database().execute(
                "INSERT INTO member SELECT ?1, randomblob(16), account_id, 0
                 FROM member WHERE household_id = ?2 AND id = ?3",
                (theirs.as_bytes(), mine.as_bytes(), id(SAM).as_bytes()),
            ),
        ];

        for result in refused {
            let error = result.unwrap_err().to_string();
            assert!(error.contains("constraint failed"), "{error}");
        }
    }

    #[test]
    fn removing_a_member_deletes_their_account_and_invitations() {
        let (_folder, storage) = home();
        let ada = caller(100, ADA);
        storage.add_test_household(TestHousehold {
            id: id(200),
            members: vec![
                TestMember::manager(id(ADA), "bo"),
                TestMember::manager(id(SAM), "cleo"),
                TestMember::without_login(id(KIM)),
            ],
            invitations: vec![
                invitation(21, None, SAM, LATER),
                invitation(22, None, ADA, LATER),
                invitation(23, Some(KIM), ADA, LATER),
                invitation(24, Some(SAM), ADA, LATER),
            ],
        });
        let bo = caller(200, ADA);

        storage.remove_member(&bo, id(SAM)).unwrap();

        assert_eq!(open_invitations(&storage, &bo), [id(22), id(23)]);
        let accounts = "SELECT user_name FROM account ORDER BY user_name";
        assert_eq!(rows(&storage, accounts), ["ada", "bo", "sam"]);

        storage.remove_member(&bo, id(KIM)).unwrap();

        assert_eq!(open_invitations(&storage, &bo), [id(22)]);
        assert_eq!(roles(&storage, &bo), [(id(ADA), Role::Manager, true)]);
        assert_eq!(rows(&storage, accounts), ["ada", "bo", "sam"]);
        assert_eq!(open_invitations(&storage, &ada), [id(11)]);
    }

    const NAME: &str = "bertille-longname";

    /// The files of the folder that hold the name.
    ///
    /// Windows refuses to read a file of which a part is locked, as in two files
    /// of a running server. Neither can hold a name: the lock file is empty, and
    /// `-shm` is an index of page numbers.
    fn files_with_the_name(folder: &Path) -> Vec<String> {
        let index = format!("{}-shm", super::super::DATABASE);
        let locked = [super::super::LOCK, &index];
        fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap())
            .filter(|entry| {
                !(cfg!(windows) && locked.iter().any(|name| entry.file_name() == *name))
            })
            .filter(|entry| {
                let content = fs::read(entry.path()).unwrap();
                content
                    .windows(NAME.len())
                    .any(|part| part == NAME.as_bytes())
            })
            .map(|entry| entry.file_name().into_string().unwrap())
            .collect()
    }

    /// Ada who manages, and the member whose name is looked for.
    fn with_bertille() -> (tempfile::TempDir, Storage) {
        let folder = tempfile::tempdir().unwrap();
        let storage = Storage::open(folder.path()).unwrap();
        storage.add_test_household(TestHousehold {
            id: id(100),
            members: vec![
                TestMember::manager(id(ADA), "ada"),
                TestMember::member(id(SAM), NAME),
            ],
            invitations: vec![],
        });
        (folder, storage)
    }

    #[test]
    fn a_removed_members_user_name_is_in_no_file() {
        let (folder, storage) = with_bertille();
        assert!(!files_with_the_name(folder.path()).is_empty());
        let (log, _guard) = crate::log::captured::start("info");

        storage.remove_member(&caller(100, ADA), id(SAM)).unwrap();

        assert_eq!(files_with_the_name(folder.path()), Vec::<String>::new());
        assert_eq!(log.text(), "");
    }

    /// Catches a checkpoint without a timeout of its own, not one with a long one.
    #[test]
    fn a_removal_does_not_wait_for_a_backup_that_is_reading() {
        let (folder, storage) = with_bertille();
        let database = folder.path().join(super::super::DATABASE);
        let backup = Connection::open(database).unwrap();
        backup
            .execute_batch("BEGIN; SELECT count(*) FROM account;")
            .unwrap();
        // SQLite asks this before it waits.
        let waited = Arc::new(AtomicBool::new(false));
        let asked = Arc::clone(&waited);
        storage
            .hold_database()
            .busy_handler(Some(move |_| {
                asked.store(true, Ordering::Relaxed);
                false
            }))
            .unwrap();
        let (log, _guard) = crate::log::captured::start("info");

        storage.remove_member(&caller(100, ADA), id(SAM)).unwrap();

        assert!(!waited.load(Ordering::Relaxed));
        // The usual waiting is back for what comes next.
        let timeout: u128 = storage
            .hold_database()
            .query_row("PRAGMA busy_timeout", [], |row| row.get::<_, i64>(0))
            .unwrap()
            .try_into()
            .unwrap();
        assert_eq!(timeout, super::super::BUSY_TIMEOUT.as_millis());
        let log = log.text();
        assert!(log.contains("WARN"), "{log}");
        assert!(
            log.contains("may still be in the data folder until the next start"),
            "{log}"
        );
        assert_eq!(log.lines().count(), 1, "{log}");
        assert!(!log.contains(NAME), "{log}");
        assert!(!log.contains(folder.path().to_str().unwrap()), "{log}");
        assert!(!files_with_the_name(folder.path()).is_empty());
        backup.execute_batch("COMMIT").unwrap();
        // With another connection open, closing leaves `-wal` as it is, as
        // when the server is killed.
        drop(storage);
        assert!(!files_with_the_name(folder.path()).is_empty());

        let _storage = Storage::open(folder.path()).unwrap();

        assert_eq!(files_with_the_name(folder.path()), Vec::<String>::new());
    }

    /// The data as a server without the lock in memory would see it, so that
    /// only the database keeps two changes apart.
    fn beside(folder: &Path) -> Storage {
        let database = folder.join(super::super::DATABASE);
        let connection =
            super::super::connect(&database, OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
        super::super::configure(&connection).unwrap();
        Storage {
            connection: Mutex::new(connection),
            _lock: tempfile::tempfile().unwrap(),
        }
    }

    /// What one manager does to the other.
    #[derive(Clone, Copy, Debug)]
    enum Change {
        Demote,
        Remove,
    }

    impl Change {
        fn make(self, storage: &Storage, caller: &Caller, of: Id) -> Result<(), Denied> {
            match self {
                Self::Demote => storage.change_role(caller, of, Role::Member),
                Self::Remove => storage.remove_member(caller, of),
            }
        }

        /// Whether a change was refused because this one came first.
        fn refused(self, result: &Result<(), Denied>) -> bool {
            match self {
                Self::Demote => matches!(result, Err(Denied::Refused(Refusal::NotAManager))),
                Self::Remove => matches!(result, Err(Denied::NotFound)),
            }
        }
    }

    #[test]
    fn two_managers_cannot_demote_or_remove_each_other() {
        for changes in [
            [Change::Demote, Change::Demote],
            [Change::Remove, Change::Demote],
            [Change::Remove, Change::Remove],
        ] {
            only_the_first_succeeds(changes);
        }
    }

    /// Ada and Sam, both managers, make these changes to each other at once.
    fn only_the_first_succeeds(changes: [Change; 2]) {
        let folder = tempfile::tempdir().unwrap();
        let storage = Storage::open(folder.path()).unwrap();
        let other = beside(folder.path());

        for round in 0..20 {
            storage
                .hold_database()
                .execute_batch("DELETE FROM member; DELETE FROM account; DELETE FROM household;")
                .unwrap();
            storage.add_test_household(TestHousehold {
                id: id(100),
                members: vec![
                    TestMember::manager(id(ADA), "ada"),
                    TestMember::manager(id(SAM), "sam"),
                ],
                invitations: vec![],
            });
            // SQLite would sleep while it waits, and so let the other change
            // finish all of its work first, even in more than one transaction.
            // Each round, as a removal brings the usual waiting back.
            for server in [&storage, &other] {
                server
                    .hold_database()
                    .busy_handler(Some(|_| {
                        std::thread::yield_now();
                        true
                    }))
                    .unwrap();
            }
            let barrier = Barrier::new(2);
            let make = |change: Change, storage: &Storage, by: u8, of: u8| {
                barrier.wait();
                change.make(storage, &caller(100, by), id(of))
            };

            let results = std::thread::scope(|scope| {
                let first = scope.spawn(|| make(changes[0], &storage, ADA, SAM));
                let second = scope.spawn(|| make(changes[1], &other, SAM, ADA));
                [first.join().unwrap(), second.join().unwrap()]
            });

            let one_refused = match &results {
                [Ok(()), second] => changes[0].refused(second),
                [first, Ok(())] => changes[1].refused(first),
                _ => false,
            };
            assert!(one_refused, "{changes:?}, round {round}: {results:?}");
            let managers = rows(&storage, "SELECT hex(id) FROM member WHERE manager = 1");
            assert_eq!(managers.len(), 1, "{changes:?}, round {round}");
        }
    }

    #[test]
    fn expired_invitations_are_not_listed() {
        let (_folder, storage) = home();
        let ada = caller(100, ADA);
        storage.add_test_household(TestHousehold {
            id: id(200),
            members: vec![TestMember::manager(id(ADA), "bo")],
            invitations: vec![invitation(21, None, ADA, 1000)],
        });
        let bo = caller(200, ADA);

        let listed = |now| storage.invitations(&bo, now).unwrap();

        assert_eq!(
            listed(999),
            [Invitation {
                id: id(21),
                member: None,
                expires_at: 1000
            }]
        );
        assert_eq!(listed(1000), []);
        assert_eq!(listed(1001), []);
        assert_eq!(open_invitations(&storage, &ada), [id(11)]);
    }

    #[test]
    fn a_manager_cancels_an_open_invitation_and_no_other() {
        let (_folder, storage) = home();
        let (ada, sam) = (caller(100, ADA), caller(100, SAM));

        for unknown in [11, 99] {
            let refused = storage.cancel_invitation(&sam, id(unknown), 0);
            assert!(
                matches!(refused, Err(Denied::Refused(Refusal::NotAManager))),
                "{refused:?}"
            );
        }
        let unknown = storage.cancel_invitation(&ada, id(99), 0);
        let expired = storage.cancel_invitation(&ada, id(11), LATER);

        assert!(matches!(unknown, Err(Denied::NotFound)), "{unknown:?}");
        assert!(matches!(expired, Err(Denied::NotFound)), "{expired:?}");
        assert_eq!(open_invitations(&storage, &ada), [id(11)]);

        storage.cancel_invitation(&ada, id(11), LATER - 1).unwrap();

        assert_eq!(open_invitations(&storage, &ada), []);
    }

    #[test]
    fn expired_invitations_are_deleted_at_the_start() {
        let (folder, storage) = home();
        storage.add_test_household(TestHousehold {
            id: id(200),
            members: vec![TestMember::manager(id(ADA), "bo")],
            invitations: vec![
                invitation(21, None, ADA, 1),
                invitation(22, None, ADA, LATER),
            ],
        });
        drop(storage);

        let storage = Storage::open(folder.path()).unwrap();

        let left = rows(&storage, "SELECT hex(id) FROM invitation ORDER BY id");
        assert_eq!(
            left,
            [id(11), id(22)].map(|id| id.to_string().to_uppercase())
        );
    }

    #[test]
    fn a_server_starts_when_expired_invitations_cannot_be_deleted() {
        let (folder, storage) = home();
        let bo = caller(200, ADA);
        storage.add_test_household(TestHousehold {
            id: id(200),
            members: vec![TestMember::manager(id(ADA), "bo")],
            invitations: vec![invitation(21, None, ADA, 1)],
        });
        storage
            .hold_database()
            .execute_batch(
                "CREATE TRIGGER refuse BEFORE DELETE ON invitation
                 BEGIN SELECT RAISE(ABORT, 'secret of bo'); END",
            )
            .unwrap();
        drop(storage);
        let (log, _guard) = crate::log::captured::start("info");

        let storage = Storage::open(folder.path()).unwrap();

        assert_eq!(storage.invitations(&bo, 2).unwrap(), []);
        let log = log.text();
        assert_eq!(log.lines().count(), 1, "{log}");
        assert!(log.contains("WARN"), "{log}");
        assert!(
            log.contains("Could not delete the expired invitations (Some(ConstraintViolation))"),
            "{log}"
        );
        assert!(!log.contains("secret"), "{log}");
        assert!(!log.contains(folder.path().to_str().unwrap()), "{log}");
    }

    #[test]
    fn every_function_ignores_another_household() {
        let (_folder, storage) = home();
        // It uses some of the same identifiers, and some of its own. A change
        // that leaked would show: Sam's namesake is no manager there, and Ada's
        // is one.
        storage.add_test_household(TestHousehold {
            id: id(200),
            members: vec![
                TestMember::manager(id(ADA), "bo"),
                TestMember::member(id(SAM), "cleo"),
                TestMember::without_login(id(4)),
            ],
            invitations: vec![
                invitation(11, None, SAM, LATER),
                invitation(21, Some(4), ADA, LATER),
            ],
        });
        let theirs = everything_of(&storage, 200);
        let ada = caller(100, ADA);
        let unchanged = |step: &str| assert_eq!(everything_of(&storage, 200), theirs, "{step}");
        let not_found = |result: Result<(), Denied>| {
            assert!(matches!(result, Err(Denied::NotFound)), "{result:?}");
        };

        assert_eq!(roles(&storage, &ada).len(), 3);
        unchanged("members");
        assert_eq!(open_invitations(&storage, &ada), [id(11)]);
        unchanged("invitations");
        not_found(storage.change_role(&ada, id(4), Role::Member));
        unchanged("change_role of theirs");
        storage.change_role(&ada, id(SAM), Role::Manager).unwrap();
        unchanged("a promotion");
        storage.change_role(&ada, id(ADA), Role::Member).unwrap();
        unchanged("a demotion");
        let sam = caller(100, SAM);
        storage.change_role(&sam, id(ADA), Role::Manager).unwrap();
        unchanged("the role given back");
        not_found(storage.remove_member(&ada, id(4)));
        unchanged("remove_member of theirs");
        storage.remove_member(&ada, id(SAM)).unwrap();
        unchanged("remove_member");
        not_found(storage.cancel_invitation(&ada, id(21), 0));
        unchanged("cancel_invitation of theirs");
        storage.cancel_invitation(&ada, id(11), 0).unwrap();
        unchanged("cancel_invitation");

        // Someone who says they are of a household that they are not of.
        let intruder = caller(200, KIM);
        not_found(storage.members(&intruder).map(drop));
        not_found(storage.invitations(&intruder, 0).map(drop));
        not_found(storage.change_role(&intruder, id(ADA), Role::Member));
        not_found(storage.remove_member(&intruder, id(ADA)));
        not_found(storage.cancel_invitation(&intruder, id(11), 0));
        not_found(storage.members(&caller(99, ADA)).map(drop));
        unchanged("an intruder");
    }
}
