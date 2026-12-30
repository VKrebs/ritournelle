//! Households: their signed lists of members, the sealed records, the locked keys,
//! and the invitations beside them. `accounts` has what lets a member in.
//!
//! The signed list alone says who is a member and who may do what. The tables
//! `member` and `invitation` follow it, to tie accounts and times to it, and
//! never decide a right.

use std::fmt;

use ritournelle_core::crypto::Signature;
use ritournelle_core::keys::Older;
use ritournelle_core::record::{SealedRecord, Slot};
use ritournelle_core::roster::{self, Counted, Entry, Roster, RosterChange, SignedEntry};
use ritournelle_core::wire::{Everything, Mended, Submitted};
use ritournelle_core::{Id, Refusal, Role};
use rusqlite::{Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use tracing::warn;

use super::accounts::{AccountId, account_of, delete_unused_sessions};
use super::{Storage, without_waiting};
#[cfg(test)]
use crate::devices;

/// Who asks, as their session says. That it is still there is asked again wherever
/// something is read or changed for them.
#[derive(Clone, Copy, Debug)]
pub struct Caller {
    pub household: Id,
    pub member: Id,
    /// The fingerprint of its token.
    pub session: [u8; 32],
    /// Whether this is noted as its first use of the day.
    pub first_use_today: bool,
}

/// Why nothing was read or changed.
#[derive(Debug)]
pub enum Denied {
    /// Nobody is signed in with this session, or not any more.
    NotSignedIn,
    /// Nobody has this user name, or the password is another. Which one is not told.
    WrongNameOrPassword,
    /// The first account of this server is there already.
    AlreadySetUp,
    Refused(Refusal),
    NotFound,
    /// Something else came first: the device has to look again.
    OutOfDate,
    /// Made by a newer version than this one.
    TooNew,
    /// The clock of the device is wrong.
    WrongTime,
    /// The list of members grew too fast. Later it may be longer.
    TooMany,
    /// The household has as many members with a login and open invitations as it can.
    Full,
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
            roster::Refused::WrongTime => Self::WrongTime,
            roster::Refused::Full => Self::Full,
            // The second is said of whole lists, and only to devices.
            roster::Refused::Broken | roster::Refused::OtherList => Self::Broken,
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
    pub fn everything(&self, caller: &Caller) -> Result<Everything, Denied> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let (entries, _) = list_for(&transaction, caller)?;
        let household = caller.household;
        Ok(Everything {
            entries,
            locks: locks_of(&transaction, caller)?,
            older: older_keys(&transaction, household)?,
            records: records(&transaction, household)?,
        })
    }

    /// Takes a signed change of the list of members, with what has to come with
    /// it: all of it is stored, or nothing.
    ///
    /// The server cannot tell whether a lock gives the new key, whether the older
    /// keys are right, and what the record says. The devices check that.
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
        submitted.check(&roster, now)?;
        check_limits(&transaction, &entries, &entry, now)?;

        let deleted = store(&transaction, &roster, submitted, &entry, now)?;
        transaction.commit()?;
        if deleted {
            empty_wal(&connection);
        }
        Ok(())
    }

    /// Takes older household keys that a member sealed again with the present one: all
    /// of them, or none. They are kept beside those that are there, and each member has
    /// one place for each.
    ///
    /// The server cannot tell whether they are right. The devices take the first that
    /// is.
    pub fn mend(&self, caller: &Caller, mended: &Mended) -> Result<(), Denied> {
        let mut connection = self.connection();
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (_, roster) = list_for(&transaction, caller)?;
        let mut there = Vec::new();
        for older in &mended.older {
            there.push(older_key_by(&transaction, caller, older)?);
        }
        // Sent again by a device that did not get the answer.
        let sent = mended.older.iter().map(|older| Some(&older.sealed));
        if !there.is_empty() && there.iter().map(Option::as_ref).eq(sent) {
            return Ok(());
        }
        mended.check(&roster)?;
        // Another device of this member was first, which is no fault of this one.
        if there.iter().any(Option::is_some) {
            return Err(Denied::OutOfDate);
        }
        for older in &mended.older {
            insert_older_key(&transaction, caller.household, caller.member, older)?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Takes a sealed record in the place of the one before it.
    ///
    /// The server sees whose record it is and who sends it, but not what it says.
    /// So it cannot tell that something was left out, or whether the parts inside are
    /// signed at all. The devices check that, and leave out what was not allowed.
    pub fn write_record(&self, caller: &Caller, record: &SealedRecord) -> Result<(), Denied> {
        let mut connection = self.connection();
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (_, roster) = list_for(&transaction, caller)?;
        let present = record_in(&transaction, caller.household, record.slot)?;
        // Sent again by a device that did not get the answer.
        if present.as_ref() == Some(record) {
            return Ok(());
        }
        let version = present.map(|present| present.version);
        record.check(caller.member, version, &roster)?;

        put_record(&transaction, caller.household, record)?;
        transaction.commit()?;
        Ok(())
    }

    /// Deletes what has expired at `now`, and what an earlier change deleted but could
    /// not clear from the files. For the start of a server, which starts also when this
    /// fails, and for every hour while it runs.
    pub fn clear_the_past(&self, now: i64) {
        let connection = self.connection();
        // Their locks go with them.
        let deleted = connection.execute("DELETE FROM invitation WHERE expires_at <= ?1", [now]);
        if let Err(failure) = deleted {
            // Only the kind of the failure: its message may hold data.
            let kind = failure.sqlite_error_code();
            warn!(
                "Could not delete the expired invitations ({kind:?}). Nobody can use them, \
                 and the server tries again every hour. Check the free disk space."
            );
        }
        if let Err(failure) = delete_unused_sessions(&connection, now) {
            let kind = failure.sqlite_error_code();
            warn!(
                "Could not delete the sessions that ended ({kind:?}). Nobody can use them, and \
                 the server tries again every hour. Check the free disk space."
            );
        }
        empty_wal(&connection);
    }
}

/// The list of members of the caller's household. Its signatures were checked
/// when each entry came.
///
/// Whoever is not in it, or has no login there, learns nothing more. Nor does anyone
/// whose session ended, also while their request was on its way.
fn list_for(
    transaction: &Transaction<'_>,
    caller: &Caller,
) -> Result<(Vec<SignedEntry>, Roster), Denied> {
    account_of(transaction, caller)?;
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

const DAY: i64 = 24 * 3600;

/// How many changes that close nothing the server takes: a number of days, the most
/// renewals of keys by one member in these days, and the most other changes in a
/// household. The two are counted apart, so that nobody uses up what another needs to
/// shut out a lost device.
///
/// Renewing their keys is all that a plain member can do to the list, and each time
/// everyone gets another household key.
const LIMITS: [(i64, usize, usize); 2] = [(1, 5, 100), (365, 30, 1000)];

/// Whether the list does not grow too fast with this entry. `entries` are those
/// before it. What closes something is never refused.
fn check_limits(
    transaction: &Transaction<'_>,
    entries: &[SignedEntry],
    entry: &Entry,
    now: i64,
) -> Result<(), Denied> {
    let Some(counted) = entry.change.counted() else {
        return Ok(());
    };
    let times = times_of_receipt(transaction, entry.household)?;
    for (days, most_of_one, most_of_all) in LIMITS {
        let most = match counted {
            Counted::ForTheAuthor => most_of_one,
            Counted::ForTheHousehold => most_of_all,
        };
        // None from the future, which are there if the clock of the server was wrong.
        let recent = times
            .iter()
            .zip(entries)
            .filter(|(at, _)| (now - days * DAY + 1..=now).contains(*at));
        let mut count = 0;
        for (_, signed) in recent {
            let earlier = signed.read().map_err(|_| Denied::BadList)?;
            let same = counted == Counted::ForTheHousehold || earlier.by == entry.by;
            count += usize::from(earlier.change.counted() == Some(counted) && same);
        }
        if count >= most {
            return Err(Denied::TooMany);
        }
    }
    Ok(())
}

/// When the server received each entry of the list, in the order of `entries`.
fn times_of_receipt(transaction: &Transaction<'_>, household: Id) -> rusqlite::Result<Vec<i64>> {
    transaction
        .prepare("SELECT received_at FROM roster_entry WHERE household_id = ?1 ORDER BY number")?
        .query_map([household.as_bytes()], |row| row.get(0))?
        .collect()
}

/// Stores a change that was checked, with all that came with it. `roster` is the
/// list with the change. Tells whether something was deleted, which should then be
/// in no file any more.
fn store(
    transaction: &Transaction<'_>,
    roster: &Roster,
    submitted: &Submitted,
    entry: &Entry,
    now: i64,
) -> rusqlite::Result<bool> {
    let household = roster.household();
    insert_entry(transaction, household, entry.number, &submitted.entry, now)?;
    let deleted = follow(transaction, roster, now)?;
    insert_keys(transaction, roster, submitted, entry.by, now)?;
    if let Some(record) = &submitted.record {
        put_record(transaction, household, record)?;
    }
    if let (true, RosterChange::Remove { of }) = (submitted.forget, &entry.change) {
        delete_record(transaction, household, Slot::Member(*of))?;
    }
    Ok(deleted)
}

/// Stores the founding of a household, which was checked, with its first records.
/// `roster` is the list with it, and `account` that of the founder.
pub(super) fn found(
    transaction: &Transaction<'_>,
    roster: &Roster,
    founding: &Submitted,
    records: [&SealedRecord; 2],
    account: AccountId,
    now: i64,
) -> Result<(), Denied> {
    let household = roster.household();
    let entry = founding.entry.read()?;
    insert_household(transaction, household, now)?;
    // Before the list is followed, as a manager has an account.
    give_account(transaction, household, entry.by, account, Role::Manager)?;
    store(transaction, roster, founding, &entry, now)?;
    for record in records {
        put_record(transaction, household, record)?;
    }
    Ok(())
}

fn insert_household(
    transaction: &Transaction<'_>,
    household: Id,
    now: i64,
) -> rusqlite::Result<usize> {
    transaction.execute(
        "INSERT INTO household (id, created_at) VALUES (?1, ?2)",
        (household.as_bytes(), now),
    )
}

/// Ties an account to a member, who may be there without one.
fn give_account(
    transaction: &Transaction<'_>,
    household: Id,
    member: Id,
    account: AccountId,
    role: Role,
) -> rusqlite::Result<usize> {
    transaction.execute(
        "INSERT INTO member (household_id, id, account_id, manager) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT DO UPDATE SET account_id = excluded.account_id",
        (
            household.as_bytes(),
            member.as_bytes(),
            account,
            role == Role::Manager,
        ),
    )
}

pub(super) fn entries(
    transaction: &Transaction<'_>,
    household: Id,
) -> Result<Vec<SignedEntry>, Denied> {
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
             WHERE household_id = ?1 ORDER BY sealed_with, number, sent_by",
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

/// What the caller sent before in the place of this one.
fn older_key_by(
    transaction: &Transaction<'_>,
    caller: &Caller,
    older: &Older,
) -> rusqlite::Result<Option<Vec<u8>>> {
    transaction
        .query_row(
            "SELECT sealed FROM older_key
             WHERE household_id = ?1 AND sealed_with = ?2 AND number = ?3 AND sent_by = ?4",
            (
                caller.household.as_bytes(),
                older.sealed_with,
                older.number,
                caller.member.as_bytes(),
            ),
            |row| row.get(0),
        )
        .optional()
}

fn insert_older_key(
    transaction: &Transaction<'_>,
    household: Id,
    sent_by: Id,
    older: &Older,
) -> rusqlite::Result<usize> {
    transaction.execute(
        "INSERT INTO older_key (household_id, number, sealed_with, sent_by, sealed)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        (
            household.as_bytes(),
            older.number,
            older.sealed_with,
            sent_by.as_bytes(),
            &older.sealed,
        ),
    )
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

fn insert_entry(
    transaction: &Transaction<'_>,
    household: Id,
    number: u32,
    signed: &SignedEntry,
    now: i64,
) -> rusqlite::Result<usize> {
    transaction.execute(
        "INSERT INTO roster_entry
         (household_id, number, content, signature, second, received_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        (
            household.as_bytes(),
            number,
            &signed.entry,
            signed.signature.as_bytes(),
            signed.second.as_ref().map(Signature::as_bytes),
            now,
        ),
    )
}

/// Makes `member` and `invitation` say what the list says, after any change of
/// it. The locks of whoever goes, and their account with all that lets them in, go
/// with them. Of the open invitations in the list, only those that have not expired at
/// `now` are there. Tells whether anything was deleted.
fn follow(transaction: &Transaction<'_>, roster: &Roster, now: i64) -> rusqlite::Result<bool> {
    let household = roster.household();
    let mut open = roster.invitations();
    open.retain(|invitation| invitation.expires_at > now);
    let people = roster.people();
    let mut deleted = false;

    // Before the members that they point to.
    for id in ids(transaction, "invitation", household)? {
        if !open.iter().any(|invitation| invitation.id == id) {
            transaction.execute(
                "DELETE FROM invitation WHERE household_id = ?1 AND id = ?2",
                (household.as_bytes(), id.as_bytes()),
            )?;
            deleted = true;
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
            deleted = true;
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
        transaction.execute(
            "INSERT INTO invitation (household_id, id, member_id, invited_by, expires_at)
             VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT DO NOTHING",
            (
                household.as_bytes(),
                invitation.id.as_bytes(),
                invitation.to.map(|member| *member.as_bytes()),
                invitation.by.as_bytes(),
                invitation.expires_at,
            ),
        )?;
    }
    Ok(deleted)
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

/// Adds what came with a change to the keys that are there. None is ever replaced:
/// any new one may turn out to be useless, and then those before it are needed.
///
/// The clock of the device may be behind, so that it locked the key for an
/// invitation that has expired at `now`. That lock is not kept.
fn insert_keys(
    transaction: &Transaction<'_>,
    roster: &Roster,
    submitted: &Submitted,
    by: Id,
    now: i64,
) -> rusqlite::Result<()> {
    let invitations = roster.invitations();
    for (holder, locked) in &submitted.locks {
        let invitation = invitations.iter().find(|one| one.id == *holder);
        if invitation.is_none_or(|one| one.expires_at > now) {
            insert_lock(transaction, roster, *holder, invitation.is_some(), locked)?;
        }
    }
    for older in &submitted.older {
        insert_older_key(transaction, roster.household(), by, older)?;
    }
    Ok(())
}

/// The present household key, locked for a member or for an invitation.
fn insert_lock(
    transaction: &Transaction<'_>,
    roster: &Roster,
    holder: Id,
    invited: bool,
    locked: &[u8],
) -> rusqlite::Result<usize> {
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
pub(super) fn empty_wal(connection: &Connection) {
    // Without waiting: a backup that is reading would hold up every request.
    // What was deleted stays deleted, and this is done again every hour.
    let emptied = without_waiting(connection, |connection| {
        connection.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
            Ok(row.get::<_, i64>(0)? == 0)
        })
    });
    if !matches!(emptied, Ok(true)) {
        warn!(
            "Deleted data may still be in the data folder: it could not be cleared now, as while \
             a backup is being made. The server tries again every hour."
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

    /// Takes the founding of a household, or the change with which someone comes in:
    /// `roster` is the list with it. It is checked and stored as any other change,
    /// with an account beside it. No address takes the second yet, and the first only on
    /// a new server.
    pub fn add_test_login(
        &self,
        roster: &Roster,
        submitted: &Submitted,
        user_name: &str,
        now: i64,
    ) -> Result<(), Denied> {
        submitted.check(roster, now)?;
        let entry = submitted.entry.read().unwrap();
        let household = roster.household();
        let mut connection = self.hold_database();
        let transaction = connection.transaction().unwrap();
        // The founder manages the household, and nobody else who comes in does.
        let role = if roster.number() == 1 {
            insert_household(&transaction, household, now).unwrap();
            Role::Manager
        } else {
            Role::Member
        };
        let account = devices::insert_login(&transaction, household, entry.by, user_name, now);
        give_account(&transaction, household, entry.by, account, role).unwrap();
        store(&transaction, roster, submitted, &entry, now).unwrap();
        transaction.commit().unwrap();
        Ok(())
    }

    /// Stores entries as a server that checks nothing. The first has this number.
    pub fn put_test_entries(&self, household: Id, first: u32, entries: &[SignedEntry], at: i64) {
        let mut connection = self.hold_database();
        let transaction = connection.transaction().unwrap();
        for (number, entry) in (first..).zip(entries) {
            insert_entry(&transaction, household, number, entry, at).unwrap();
        }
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
                "account" => "(SELECT household_id FROM member WHERE account_id = one.id)",
                "password" | "recovery" | "session" => {
                    "(SELECT household_id FROM member WHERE member.account_id = one.account_id)"
                }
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
                "SELECT concat_ws(' ', '{table}', {row}) FROM {table} AS one WHERE {only} ORDER BY 1"
            )));
        }
        found
    }
}

#[cfg(test)]
mod tests;
