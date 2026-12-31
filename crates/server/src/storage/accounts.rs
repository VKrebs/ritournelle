//! Accounts: their passwords, the locked keys of their members, and their sessions.

use std::path::Path;

use anyhow::{Context, anyhow};
use ritournelle_core::Id;
use ritournelle_core::crypto::{self, Secret, fingerprint};
use ritournelle_core::device::DeviceName;
use ritournelle_core::unlock::{Proof, UserName, Work};
use ritournelle_core::wire::{Message, PasswordLock, SetUp, SignIn, SignedIn};
use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior};

use super::households::{Caller, Denied, empty_wal, entries, found};
use super::{Storage, connect, make_self_contained, without_waiting};
use crate::random;
use crate::sessions::{self, Token};
use crate::sign_in::is_settled;

/// What names an account. Only the server knows it.
pub type AccountId = [u8; 16];

/// What a new account begins with.
pub struct Login<'a> {
    pub user_name: &'a UserName,
    pub work: &'a Work,
    pub proof: &'a Proof,
    pub password_lock: &'a [u8],
    pub recovery_lock: &'a [u8],
}

// Each function asks, checks and writes in one transaction. What is done for a caller
// begins with `account_of`, which gives what the rest needs, so that nobody forgets it.
impl Storage {
    /// Whether anyone can sign in here at all. If not, the server is new.
    pub fn has_account(&self) -> Result<bool, Denied> {
        Ok(is_set_up(&self.connection())?)
    }

    /// Whose session has this token, or `None` if it is no session or none any more. The
    /// first use of a day is noted.
    pub fn caller_of(&self, token: &Token, now: i64) -> Result<Option<Caller>, Denied> {
        let connection = self.connection();
        let (session, today) = (token.fingerprint(), sessions::day(now));
        let found = connection
            .query_row(
                "SELECT member.household_id, member.id, session.last_used_on
                 FROM session JOIN member USING (account_id)
                 WHERE token_hash = ?1 AND last_used_on > ?2",
                (session, sessions::last_day_that_ended(now)),
                |row| {
                    let (household, member) = (row.get(0)?, row.get(1)?);
                    let last: i64 = row.get(2)?;
                    Ok((Id::from_bytes(household), Id::from_bytes(member), last))
                },
            )
            .optional()?;
        Ok(found.map(|(household, member, last)| Caller {
            household,
            member,
            session,
            // Only forwards: a clock that is behind for a while would otherwise end
            // the session once it is right again.
            first_use_today: last < today && note_use(&connection, &session, today),
        }))
    }

    /// The work for the password of this user, also if nobody has that name.
    pub fn work_for(&self, user_name: &UserName) -> Result<Work, Denied> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let secret = transaction.query_row("SELECT secret FROM server", [], |row| row.get(0))?;
        // Made in any case, so that it takes as long for a name that someone has.
        let nobodys = Work::for_nobody(user_name, &Secret::from_bytes(secret));
        let password = password_of(&transaction, user_name)?;
        Ok(password.map_or(nobodys, |password| password.work))
    }

    /// Opens a session for whoever knows the password.
    pub fn sign_in(&self, asked: &SignIn, now: i64) -> Result<(SignedIn, Token), Denied> {
        let mut connection = self.connection();
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let password = password_of(&transaction, &asked.user_name)?;
        // Compared in any case too.
        let expected = password.as_ref().map_or([0; 32], |one| one.check_value);
        let right = crypto::is_same(&check_value(&asked.proof), &expected);
        let Some(password) = password.filter(|_| right) else {
            return Err(Denied::WrongNameOrPassword);
        };
        let (household, member) = member_of(&transaction, password.account)?;
        let token = Token::random().map_err(Denied::Failed)?;
        insert_session(&transaction, password.account, &token, &asked.device, now)?;
        transaction.commit()?;
        let signed_in = SignedIn {
            household,
            member,
            lock: password.lock,
        };
        Ok((signed_in, token))
    }

    /// Begins the household of a new server, with the account of its first manager, and
    /// signs them in: all of it, or nothing. The caller has checked the setup code.
    ///
    /// The same sent again, by a device that did not get the answer, only signs in.
    pub fn set_up(&self, asked: &SetUp, now: i64) -> Result<Token, Denied> {
        let mut connection = self.connection();
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let account = if is_set_up(&transaction)? {
            set_up_with(&transaction, asked)?.ok_or(Denied::AlreadySetUp)?
        } else {
            begin(&transaction, asked, now)?
        };
        let token = Token::random().map_err(Denied::Failed)?;
        insert_session(&transaction, account, &token, &asked.device, now)?;
        transaction.commit()?;
        Ok(token)
    }

    /// Takes a lock of the caller's keys in the place of the one that their password
    /// opened until now.
    pub fn replace_password_lock(&self, caller: &Caller, new: &PasswordLock) -> Result<(), Denied> {
        let mut connection = self.connection();
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let account = account_of(&transaction, caller)?;
        new.check()?;
        let replaced = transaction.execute(
            "UPDATE password SET lock = ?2 WHERE account_id = ?1",
            (account, &new.lock),
        )?;
        // Someone who signs in without a password has no lock to replace.
        if replaced == 0 {
            return Err(Denied::NotFound);
        }
        transaction.commit()?;
        Ok(())
    }

    /// Ends the session of the caller, and leaves nothing of it in the files.
    pub fn end_session(&self, caller: &Caller) -> Result<(), Denied> {
        let mut connection = self.connection();
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        account_of(&transaction, caller)?;
        transaction.execute(
            "DELETE FROM session WHERE token_hash = ?1",
            [caller.session],
        )?;
        transaction.commit()?;
        empty_wal(&connection);
        Ok(())
    }
}

/// The account of the caller, if their session is still there. It may have ended since
/// `caller_of` found it, while the rest of the request was on its way.
pub(super) fn account_of(
    transaction: &Transaction<'_>,
    caller: &Caller,
) -> Result<AccountId, Denied> {
    let account = transaction
        .query_row(
            "SELECT account_id FROM session JOIN member USING (account_id)
             WHERE token_hash = ?1 AND household_id = ?2 AND member.id = ?3",
            (
                caller.session,
                caller.household.as_bytes(),
                caller.member.as_bytes(),
            ),
            |row| row.get(0),
        )
        .optional()?;
    account.ok_or(Denied::NotSignedIn)
}

fn is_set_up(connection: &Connection) -> rusqlite::Result<bool> {
    connection.query_row("SELECT EXISTS (SELECT 1 FROM account)", [], |row| {
        row.get(0)
    })
}

/// Stores a first household with its account.
fn begin(transaction: &Transaction<'_>, asked: &SetUp, now: i64) -> Result<AccountId, Denied> {
    if !is_settled(&asked.user_name) {
        return Err(Denied::Broken);
    }
    let roster = asked.check(now)?;
    let login = Login {
        user_name: &asked.user_name,
        work: &asked.work,
        proof: &asked.proof,
        password_lock: &asked.password_lock,
        recovery_lock: &asked.recovery_lock,
    };
    let account = insert_account(transaction, &login, now)?;
    let records = [&asked.settings, &asked.profile];
    found(transaction, &roster, &asked.founding, records, account, now)?;
    Ok(account)
}

/// The account that was made with this very message, if there is one: its password is
/// the same, and it is that of the founder, with this founding.
fn set_up_with(transaction: &Transaction<'_>, asked: &SetUp) -> Result<Option<AccountId>, Denied> {
    let password = password_of(transaction, &asked.user_name)?;
    let sent = check_value(&asked.proof);
    let Some(password) = password.filter(|one| crypto::is_same(&one.check_value, &sent)) else {
        return Ok(None);
    };
    let (household, member) = member_of(transaction, password.account)?;
    let founding = &asked.founding.entry;
    let same =
        entries(transaction, household)?.first() == Some(founding) && founding.read()?.by == member;
    Ok(same.then_some(password.account))
}

/// Whose account this is, and in which household.
fn member_of(transaction: &Transaction<'_>, account: AccountId) -> rusqlite::Result<(Id, Id)> {
    transaction.query_row(
        "SELECT household_id, id FROM member WHERE account_id = ?1",
        [account],
        |row| Ok((Id::from_bytes(row.get(0)?), Id::from_bytes(row.get(1)?))),
    )
}

/// Writes the day on which a session is used. Tells whether it did: if the database is
/// busy, nobody waits for this, and the next use is noted instead.
fn note_use(connection: &Connection, session: &[u8; 32], today: i64) -> bool {
    let noted = without_waiting(connection, |connection| {
        connection.execute(
            "UPDATE session SET last_used_on = ?2 WHERE token_hash = ?1",
            (session, today),
        )
    });
    noted.is_ok()
}

/// Deletes the sessions that ended because nobody used them.
pub(super) fn delete_unused_sessions(connection: &Connection, now: i64) -> rusqlite::Result<usize> {
    connection.execute(
        "DELETE FROM session WHERE last_used_on <= ?1",
        [sessions::last_day_that_ended(now)],
    )
}

/// Ends all sessions in a database that no server uses yet: one of them may have been
/// ended since it was saved. It stays a single file, with nothing left of them inside.
pub fn end_every_session(database: &Path) -> anyhow::Result<()> {
    let end = || {
        let connection = connect(database, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        connection.pragma_update(None, "secure_delete", true)?;
        // One from before there were sessions has no such table.
        if connection.table_exists(None, "session")? {
            connection.execute("DELETE FROM session", [])?;
        }
        drop(connection);
        make_self_contained(database)
    };
    end().context(
        "Could not end the sessions in the backup, so nothing was changed. Check the free disk \
         space and the permissions of the data folder, then restore again.",
    )
}

/// What the server has to check a password, and what it opens.
struct Password {
    account: AccountId,
    work: Work,
    check_value: [u8; 32],
    lock: Vec<u8>,
}

/// The password of this user, if there is one. The database is asked as much for a name
/// that nobody has.
fn password_of(
    transaction: &Transaction<'_>,
    user_name: &UserName,
) -> Result<Option<Password>, Denied> {
    let account: Option<AccountId> = transaction
        .query_row(
            "SELECT id FROM account WHERE user_name = ?1",
            [user_name.as_str()],
            |row| row.get(0),
        )
        .optional()?;
    let password: Option<(Vec<u8>, [u8; 32], Vec<u8>)> = transaction
        .query_row(
            "SELECT work, check_value, lock FROM password WHERE account_id = ?1",
            [account.unwrap_or_default()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let (Some(account), Some((work, check_value, lock))) = (account, password) else {
        return Ok(None);
    };
    let work = Work::from_bytes(&work)
        .map_err(|_| Denied::Failed(anyhow!("the stored work of a password cannot be read")))?;
    Ok(Some(Password {
        account,
        work,
        check_value,
        lock,
    }))
}

/// What the server keeps to check a password. Whoever gets it cannot sign in with it, as
/// the proof cannot be worked out from it. They can try passwords against it, and each
/// try costs the work that a device has with one.
fn check_value(proof: &Proof) -> [u8; 32] {
    fingerprint("ritournelle/v1/password-check", proof.as_bytes())
}

pub fn insert_account(
    transaction: &Transaction<'_>,
    login: &Login<'_>,
    now: i64,
) -> Result<AccountId, Denied> {
    let account: AccountId = random::bytes().map_err(Denied::Failed)?;
    transaction.execute(
        "INSERT INTO account (id, user_name, created_at) VALUES (?1, ?2, ?3)",
        (account, login.user_name.as_str(), now),
    )?;
    transaction.execute(
        "INSERT INTO password (account_id, work, check_value, lock) VALUES (?1, ?2, ?3, ?4)",
        (
            account,
            login.work.to_bytes(),
            check_value(login.proof),
            login.password_lock,
        ),
    )?;
    transaction.execute(
        "INSERT INTO recovery (account_id, lock) VALUES (?1, ?2)",
        (account, login.recovery_lock),
    )?;
    Ok(account)
}

pub fn insert_session(
    transaction: &Transaction<'_>,
    account: AccountId,
    token: &Token,
    device: &DeviceName,
    now: i64,
) -> rusqlite::Result<()> {
    let today = sessions::day(now);
    transaction.execute(
        "INSERT INTO session (token_hash, account_id, device, created_on, last_used_on)
         VALUES (?1, ?2, ?3, ?4, ?4)",
        (token.fingerprint(), account, device.as_str(), today),
    )?;
    Ok(())
}

#[cfg(test)]
impl Storage {
    /// Makes every question about a session fail, for tests of what happens then.
    pub fn break_sessions(&self) {
        let rename = "ALTER TABLE session RENAME TO gone";
        self.hold_database().execute_batch(rename).unwrap();
    }
}

#[cfg(test)]
mod tests;
