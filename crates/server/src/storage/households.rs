//! Households: their signed lists of members, the sealed records, the locked keys,
//! and the accounts and invitations beside them.
//!
//! The signed list alone says who is a member and who may do what. The tables
//! `member` and `invitation` follow it, to tie accounts and times to it, and
//! never decide a right.

use std::fmt;
use std::time::Duration;

use ritournelle_core::crypto::Signature;
use ritournelle_core::keys::Older;
use ritournelle_core::record::{SealedRecord, Slot};
use ritournelle_core::roster::{self, Entry, Roster, RosterChange, SignedEntry};
use ritournelle_core::wire::{Everything, Submitted};
use ritournelle_core::{Action, Id, Refusal, Role, may};
use rusqlite::{Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use tracing::warn;

use super::{BUSY_TIMEOUT, Storage};

/// How long an invitation can be used, in seconds.
const INVITATION_TIME: i64 = 7 * 24 * 3600;

/// Who asks, as their session says.
#[derive(Clone, Copy, Debug)]
pub struct Caller {
    pub household: Id,
    pub member: Id,
}

/// Why nothing was read or changed.
#[derive(Debug)]
pub enum Denied {
    Refused(Refusal),
    NotFound,
    /// Something else came first: the device has to look again.
    OutOfDate,
    /// Made by a newer version than this one.
    TooNew,
    /// No honest device sends this.
    Broken,
    /// The stored list of members does not hold together.
    BadList,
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

impl From<roster::Refused> for Denied {
    fn from(refused: roster::Refused) -> Self {
        match refused {
            roster::Refused::NotAllowed(refusal) => refusal.into(),
            roster::Refused::OutOfDate => Self::OutOfDate,
            roster::Refused::TooNew => Self::TooNew,
            roster::Refused::Broken => Self::Broken,
        }
    }
}

/// The kind of a failure, for the log: never its message, which may hold data.
pub fn kind_of(failure: &anyhow::Error) -> impl fmt::Debug + use<> {
    failure
        .downcast_ref::<rusqlite::Error>()
        .and_then(rusqlite::Error::sqlite_error_code)
}

// Each function reads the list, checks and writes in one transaction, so that
// nothing changes between the question and the change. What it calls takes a
// `Transaction`, not a connection, so that nobody forgets.
impl Storage {
    /// All that the device of the caller needs, as it was at one moment.
    pub fn everything(&self, caller: &Caller, now: i64) -> Result<Everything, Denied> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let (entries, _) = list_for(&transaction, caller)?;
        let household = caller.household;
        Ok(Everything {
            entries,
            locks: locks_of(&transaction, caller)?,
            older: older_keys(&transaction, household)?,
            records: records(&transaction, household)?,
            // For whoever can bring a new household key, which is everyone who can
            // sign in: it has to be locked for each of these.
            invitations: invitations(&transaction, household, now)?,
        })
    }

    /// Takes a signed change of the list of members, with what has to come with
    /// it: all of it is stored, or nothing.
    ///
    /// The server cannot tell whether a lock gives the new key, whether the older
    /// key is right, and what the record says. The devices check that.
    pub fn change(&self, caller: &Caller, submitted: &Submitted, now: i64) -> Result<(), Denied> {
        let mut connection = self.connection();
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (entries, mut roster) = list_for(&transaction, caller)?;
        // Sent again by a device that did not get the answer.
        if entries.contains(&submitted.entry) {
            return Ok(());
        }
        let entry = submitted.entry.read()?;
        check_sender(&entry, caller)?;
        roster.accept(&submitted.entry)?;
        let expired = delete_expired(&transaction, caller.household, now)?;
        let mut kept = invitations(&transaction, caller.household, now)?;
        if let RosterChange::Invite { invitation, .. } = entry.change {
            kept.push((invitation, now + INVITATION_TIME));
        }
        submitted.check(&roster, &kept)?;

        insert_entry(
            &transaction,
            caller.household,
            entry.number,
            &submitted.entry,
        )?;
        follow(&transaction, &roster, &kept)?;
        insert_keys(&transaction, &roster, submitted)?;
        if let Some(record) = &submitted.record {
            put_record(&transaction, caller.household, record)?;
        }
        if let (true, RosterChange::Remove { of }) = (submitted.forget, &entry.change) {
            delete_record(&transaction, caller.household, Slot::Member(*of))?;
        }
        transaction.commit()?;
        if expired > 0 || takes_something_away(&entry.change) {
            empty_wal(&connection);
        }
        Ok(())
    }

    /// Takes a sealed record in the place of the one before it.
    ///
    /// The server sees whose record it is and who sends it, but not what it says.
    /// So it cannot tell that a manager changed the name of someone who has a
    /// login, that something was left out, or whether the parts inside are signed
    /// at all. The devices check that, and leave out what was not allowed.
    pub fn write_record(&self, caller: &Caller, record: &SealedRecord) -> Result<(), Denied> {
        let mut connection = self.connection();
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (_, roster) = list_for(&transaction, caller)?;
        let present = record_in(&transaction, caller.household, record.slot)?;
        // Sent again by a device that did not get the answer.
        if present.as_ref() == Some(record) {
            return Ok(());
        }
        let action = match record.slot {
            Slot::Household => Action::ChangeTimeZone,
            // The most that anyone but the member may change there.
            Slot::Member(of) => Action::SetAway { of },
        };
        may(caller.member, &action, &roster.people())?;
        record.check_follows(present.map(|present| present.version), &roster)?;

        put_record(&transaction, caller.household, record)?;
        transaction.commit()?;
        Ok(())
    }

    /// For the start of a server: deletes what has expired, and finishes what a
    /// removal could not. A server that cannot do so starts all the same.
    pub(super) fn clear_the_past(&self) {
        let connection = self.connection();
        // Their locks go with them.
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

/// The list of members of the caller's household. Its signatures were checked
/// when each entry came.
///
/// Whoever is not in it, or has no login there, learns nothing more.
fn list_for(
    transaction: &Transaction<'_>,
    caller: &Caller,
) -> Result<(Vec<SignedEntry>, Roster), Denied> {
    let entries = entries(transaction, caller.household)?;
    if entries.is_empty() {
        return Err(Denied::NotFound);
    }
    let roster = Roster::from_checked(&entries).map_err(|_| Denied::BadList)?;
    if roster.public_of(caller.member).is_none() {
        return Err(Denied::NotFound);
    }
    Ok((entries, roster))
}

/// Whether the caller may send this entry at all. It must be their own. An honest
/// app never sends another, so this is not told as a missing right, which people
/// could be shown. It is also told before anything that the entry names is looked
/// for. Founding and joining are for people who are no members yet.
fn check_sender(entry: &Entry, caller: &Caller) -> Result<(), Denied> {
    let for_strangers = matches!(
        entry.change,
        RosterChange::Found { .. } | RosterChange::Join { .. }
    );
    if entry.by != caller.member || for_strangers {
        return Err(Denied::Broken);
    }
    Ok(())
}

/// Whether something is deleted with this change, which should then be in no file
/// any more.
fn takes_something_away(change: &RosterChange) -> bool {
    matches!(
        change,
        RosterChange::Remove { .. }
            | RosterChange::RenewKeys { .. }
            | RosterChange::CancelInvitation { .. }
    )
}

fn entries(transaction: &Transaction<'_>, household: Id) -> Result<Vec<SignedEntry>, Denied> {
    let rows = transaction
        .prepare(
            "SELECT content, signature, second FROM roster_entry
             WHERE household_id = ?1 ORDER BY number",
        )?
        .query_map([household.as_bytes()], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })?
        .collect::<rusqlite::Result<Vec<(Vec<u8>, Vec<u8>, Option<Vec<u8>>)>>>()?;
    let signature = |bytes: &[u8]| Signature::from_slice(bytes).map_err(|_| Denied::BadList);
    rows.into_iter()
        .map(|(entry, first, second)| {
            Ok(SignedEntry {
                entry,
                signature: signature(&first)?,
                second: second.as_deref().map(signature).transpose()?,
            })
        })
        .collect()
}

/// The household keys that are locked for the caller.
fn locks_of(
    transaction: &Transaction<'_>,
    caller: &Caller,
) -> rusqlite::Result<Vec<(u32, Vec<u8>)>> {
    transaction
        .prepare(
            "SELECT key_number, locked FROM key_lock
             WHERE household_id = ?1 AND member_id = ?2 ORDER BY key_number",
        )?
        .query_map(
            (caller.household.as_bytes(), caller.member.as_bytes()),
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?
        .collect()
}

fn older_keys(transaction: &Transaction<'_>, household: Id) -> rusqlite::Result<Vec<Older>> {
    transaction
        .prepare(
            "SELECT number, sealed_with, sealed FROM older_key
             WHERE household_id = ?1 ORDER BY sealed_with",
        )?
        .query_map([household.as_bytes()], |row| {
            Ok(Older {
                number: row.get(0)?,
                sealed_with: row.get(1)?,
                sealed: row.get(2)?,
            })
        })?
        .collect()
}

fn records(transaction: &Transaction<'_>, household: Id) -> rusqlite::Result<Vec<SealedRecord>> {
    transaction
        .prepare(
            "SELECT slot, version, key_number, sealed FROM record
             WHERE household_id = ?1 ORDER BY slot",
        )?
        .query_map([household.as_bytes()], read_record)?
        .collect()
}

fn record_in(
    transaction: &Transaction<'_>,
    household: Id,
    slot: Slot,
) -> rusqlite::Result<Option<SealedRecord>> {
    transaction
        .query_row(
            "SELECT slot, version, key_number, sealed FROM record
             WHERE household_id = ?1 AND slot = ?2",
            (household.as_bytes(), slot_bytes(&slot)),
            read_record,
        )
        .optional()
}

fn read_record(row: &Row<'_>) -> rusqlite::Result<SealedRecord> {
    let slot: Vec<u8> = row.get(0)?;
    Ok(SealedRecord {
        // The table lets nothing in but an identifier, or no bytes at all.
        slot: <[u8; 16]>::try_from(slot).map_or(Slot::Household, |member| {
            Slot::Member(Id::from_bytes(member))
        }),
        version: row.get(1)?,
        key: row.get(2)?,
        sealed: row.get(3)?,
    })
}

/// How the table `record` names a slot.
fn slot_bytes(slot: &Slot) -> &[u8] {
    match slot {
        Slot::Household => &[],
        Slot::Member(member) => member.as_bytes(),
    }
}

/// The invitations that can still be used at `now`, and when each expires.
fn invitations(
    transaction: &Transaction<'_>,
    household: Id,
    now: i64,
) -> rusqlite::Result<Vec<(Id, i64)>> {
    transaction
        .prepare(
            "SELECT id, expires_at FROM invitation
             WHERE household_id = ?1 AND expires_at > ?2 ORDER BY id",
        )?
        .query_map((household.as_bytes(), now), |row| {
            Ok((Id::from_bytes(row.get(0)?), row.get(1)?))
        })?
        .collect()
}

/// Their locks go with them. In the list they stay open, as it has no time.
fn delete_expired(
    transaction: &Transaction<'_>,
    household: Id,
    now: i64,
) -> rusqlite::Result<usize> {
    transaction.execute(
        "DELETE FROM invitation WHERE household_id = ?1 AND expires_at <= ?2",
        (household.as_bytes(), now),
    )
}

fn insert_entry(
    transaction: &Transaction<'_>,
    household: Id,
    number: u32,
    signed: &SignedEntry,
) -> rusqlite::Result<usize> {
    transaction.execute(
        "INSERT INTO roster_entry (household_id, number, content, signature, second)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        (
            household.as_bytes(),
            number,
            &signed.entry,
            signed.signature.as_bytes(),
            signed.second.as_ref().map(Signature::as_bytes),
        ),
    )
}

/// Makes `member` and `invitation` say what the list says, after any change of
/// it. The locks of whoever goes, and their account, go with them. Of the open
/// invitations in the list, only those in `kept` are still there, with the times
/// at which they expire.
fn follow(
    transaction: &Transaction<'_>,
    roster: &Roster,
    kept: &[(Id, i64)],
) -> rusqlite::Result<()> {
    let household = roster.household();
    let open = roster.invitations();
    let people = roster.people();

    // Before the members that they point to.
    for id in ids(transaction, "invitation", household)? {
        if !open.iter().any(|invitation| invitation.id == id) {
            transaction.execute(
                "DELETE FROM invitation WHERE household_id = ?1 AND id = ?2",
                (household.as_bytes(), id.as_bytes()),
            )?;
        }
    }
    for id in ids(transaction, "member", household)? {
        if !people.iter().any(|person| person.id == id) {
            let account: Option<[u8; 16]> = transaction.query_row(
                "DELETE FROM member WHERE household_id = ?1 AND id = ?2 RETURNING account_id",
                (household.as_bytes(), id.as_bytes()),
                |row| row.get(0),
            )?;
            transaction.execute("DELETE FROM account WHERE id = ?1", [account])?;
        }
    }
    for person in people {
        let manager = person.role == Role::Manager;
        let row = (household.as_bytes(), person.id.as_bytes(), manager);
        let there = transaction.execute(
            "UPDATE member SET manager = ?3 WHERE household_id = ?1 AND id = ?2",
            row,
        )?;
        if there == 0 {
            transaction.execute(
                "INSERT INTO member (household_id, id, manager) VALUES (?1, ?2, ?3)",
                row,
            )?;
        }
    }
    for invitation in open {
        let Some((_, expires_at)) = kept.iter().find(|(id, _)| *id == invitation.id) else {
            continue;
        };
        transaction.execute(
            "INSERT INTO invitation (household_id, id, member_id, invited_by, expires_at)
             VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT DO NOTHING",
            (
                household.as_bytes(),
                invitation.id.as_bytes(),
                invitation.to.map(|member| *member.as_bytes()),
                invitation.by.as_bytes(),
                expires_at,
            ),
        )?;
    }
    Ok(())
}

/// The identifiers in `member` or `invitation`.
fn ids(transaction: &Transaction<'_>, table: &str, household: Id) -> rusqlite::Result<Vec<Id>> {
    transaction
        .prepare(&format!("SELECT id FROM {table} WHERE household_id = ?1"))?
        .query_map([household.as_bytes()], |row| {
            Ok(Id::from_bytes(row.get(0)?))
        })?
        .collect()
}

/// Adds what came with a change to the keys that are there. None is replaced: the
/// newest may turn out to be useless, and then the ones before it are needed.
fn insert_keys(
    transaction: &Transaction<'_>,
    roster: &Roster,
    submitted: &Submitted,
) -> rusqlite::Result<()> {
    let household = roster.household();
    for (holder, locked) in &submitted.locks {
        insert_lock(transaction, roster, *holder, locked)?;
    }
    if let Some(older) = &submitted.older {
        transaction.execute(
            "INSERT INTO older_key (household_id, number, sealed_with, sealed)
             VALUES (?1, ?2, ?3, ?4)",
            (
                household.as_bytes(),
                older.number,
                older.sealed_with,
                &older.sealed,
            ),
        )?;
    }
    Ok(())
}

/// The present household key, locked for a member or for an invitation.
fn insert_lock(
    transaction: &Transaction<'_>,
    roster: &Roster,
    holder: Id,
    locked: &[u8],
) -> rusqlite::Result<usize> {
    let invited = roster.invitations().iter().any(|one| one.id == holder);
    let holder = Some(*holder.as_bytes());
    let (member, invitation) = if invited {
        (None, holder)
    } else {
        (holder, None)
    };
    transaction.execute(
        "INSERT INTO key_lock (household_id, key_number, member_id, invitation_id, locked)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        (
            roster.household().as_bytes(),
            roster.key().number,
            member,
            invitation,
            locked,
        ),
    )
}

fn put_record(
    transaction: &Transaction<'_>,
    household: Id,
    record: &SealedRecord,
) -> rusqlite::Result<usize> {
    transaction.execute(
        "INSERT INTO record (household_id, slot, version, key_number, sealed)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (household_id, slot) DO UPDATE
         SET version = excluded.version, key_number = excluded.key_number,
             sealed = excluded.sealed",
        (
            household.as_bytes(),
            slot_bytes(&record.slot),
            record.version,
            record.key,
            &record.sealed,
        ),
    )
}

fn delete_record(
    transaction: &Transaction<'_>,
    household: Id,
    slot: Slot,
) -> rusqlite::Result<usize> {
    transaction.execute(
        "DELETE FROM record WHERE household_id = ?1 AND slot = ?2",
        (household.as_bytes(), slot_bytes(&slot)),
    )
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

/// What tests need to do to a household, which takes SQL.
#[cfg(test)]
impl Storage {
    /// Makes every question about a household fail, for tests of what happens
    /// then.
    pub fn break_households(&self) {
        let rename = "ALTER TABLE roster_entry RENAME TO gone";
        self.hold_database().execute_batch(rename).unwrap();
    }

    /// Stores the founding of a household, or the entry with which someone comes
    /// in: `roster` is the list with it. Nothing is asked, until these two have
    /// addresses.
    pub fn add_test_login(
        &self,
        roster: &Roster,
        entry: &SignedEntry,
        user_name: &str,
        locked: &[u8],
    ) {
        let member = entry.read().unwrap().by;
        let household = roster.household();
        let home = household.as_bytes();
        let mut connection = self.hold_database();
        let transaction = connection.transaction().unwrap();
        transaction
            .execute(
                "INSERT INTO household VALUES (?1, unixepoch()) ON CONFLICT DO NOTHING",
                [home],
            )
            .unwrap();
        let account: [u8; 16] = transaction
            .query_row(
                "INSERT INTO account VALUES (randomblob(16), ?1, unixepoch()) RETURNING id",
                [user_name],
                |row| row.get(0),
            )
            .unwrap();
        // The founder manages the household, and nobody else who comes in does.
        transaction
            .execute(
                "INSERT INTO member VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT DO UPDATE SET account_id = excluded.account_id",
                (home, member.as_bytes(), account, roster.number() == 1),
            )
            .unwrap();
        insert_entry(&transaction, household, roster.number(), entry).unwrap();
        let kept = invitations(&transaction, household, 0).unwrap();
        follow(&transaction, roster, &kept).unwrap();
        insert_lock(&transaction, roster, member, locked).unwrap();
        transaction.commit().unwrap();
    }

    /// Stores an entry as a server that checks nothing.
    pub fn put_test_entry(&self, household: Id, number: u32, entry: &SignedEntry) {
        let mut connection = self.hold_database();
        let transaction = connection.transaction().unwrap();
        insert_entry(&transaction, household, number, entry).unwrap();
        transaction.commit().unwrap();
    }

    /// Stores a record as a server that checks nothing.
    pub fn put_test_record(&self, household: Id, record: &SealedRecord) {
        let mut connection = self.hold_database();
        let transaction = connection.transaction().unwrap();
        put_record(&transaction, household, record).unwrap();
        transaction.commit().unwrap();
    }

    /// Every lock of a household: for whom, of which key, and the lock.
    pub fn test_locks(&self, household: Id) -> Vec<(Id, u32, Vec<u8>)> {
        self.hold_database()
            .prepare(
                "SELECT ifnull(member_id, invitation_id), key_number, locked FROM key_lock
                 WHERE household_id = ?1 ORDER BY 1, 2",
            )
            .unwrap()
            .query_map([household.as_bytes()], |row| {
                Ok((Id::from_bytes(row.get(0)?), row.get(1)?, row.get(2)?))
            })
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    /// All that is stored about one household, or about all of them: one text for
    /// each row of each table.
    pub fn everything_stored(&self, household: Option<Id>) -> Vec<String> {
        let connection = self.hold_database();
        let texts = |query: &str| -> Vec<String> {
            let mut statement = connection.prepare(query).unwrap();
            let rows = statement.query_map([], |row| row.get(0)).unwrap();
            rows.map(Result::unwrap).collect()
        };
        let mut found = Vec::new();
        for table in texts("SELECT name FROM sqlite_schema WHERE type = 'table'") {
            let columns = texts(&format!("SELECT name FROM pragma_table_info('{table}')"));
            let of = match table.as_str() {
                "server" => continue,
                "household" => "id",
                "account" => "(SELECT household_id FROM member WHERE account_id = account.id)",
                // Fails for a new table that does not name the household.
                _ => "household_id",
            };
            let only = household.map_or("1".into(), |id| format!("{of} = x'{id}'"));
            let row: Vec<_> = columns
                .iter()
                .map(|name| format!("quote({name})"))
                .collect();
            let row = row.join(", ");
            found.extend(texts(&format!(
                "SELECT concat_ws(' ', '{table}', {row}) FROM {table} WHERE {only} ORDER BY 1"
            )));
        }
        found
    }
}

#[cfg(test)]
mod tests;
