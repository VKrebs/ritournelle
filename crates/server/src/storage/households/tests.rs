//! The tests of `households`.

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier, Mutex};

use ritournelle_core::Person;
use ritournelle_core::crypto::fingerprint;
use ritournelle_core::keys::{self, MemberSecret};
use ritournelle_core::wire::holders;
use rusqlite::OpenFlags;
use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
use tempfile::TempDir;

use super::*;
use crate::devices::{
    A, ADA, B, BO, Device, KIM, LINK, Look, NEW, OPEN, SAM, THEIRS, UNKNOWN, a_and_b, ada, alone,
    forge, forge_renewal, id, link_of, new_keys_of, only_a, rng, sam, time_zone_of,
};
use crate::storage::now;

/// The rows that a query gives, each as one text.
fn rows(storage: &Storage, query: &str) -> Vec<String> {
    let connection = storage.hold_database();
    let mut statement = connection.prepare(query).unwrap();
    let found = statement.query_map([], |row| row.get(0)).unwrap();
    found.map(Result::unwrap).collect()
}

fn all(storage: &Storage) -> Vec<String> {
    storage.everything_stored(None)
}

fn change(storage: &Storage, by: &Device, submitted: &Submitted) -> Result<(), Denied> {
    storage.change(&by.caller(), submitted, now())
}

/// Refuses as `why` says, and stores nothing.
fn refuses(storage: &Storage, by: &Device, submitted: &Submitted, why: fn(&Denied) -> bool) {
    let before = all(storage);
    let refused = change(storage, by, submitted).unwrap_err();

    assert!(why(&refused), "{refused:?}");
    assert!(all(storage) == before, "something was stored");
}

fn not_a_manager(denied: &Denied) -> bool {
    matches!(denied, Denied::Refused(Refusal::NotAManager))
}

fn out_of_date(denied: &Denied) -> bool {
    matches!(denied, Denied::OutOfDate)
}

fn wrong_time(denied: &Denied) -> bool {
    matches!(denied, Denied::WrongTime)
}

fn not_found(denied: &Denied) -> bool {
    matches!(denied, Denied::NotFound)
}

fn broken(denied: &Denied) -> bool {
    matches!(denied, Denied::Broken)
}

/// For whom each key is locked in this storage, by the number of the key.
fn locked_for(storage: &Storage, household: u8) -> Vec<(u32, Id)> {
    let locks = storage.test_locks(id(household)).into_iter();
    let mut locks: Vec<_> = locks.map(|(holder, number, _)| (number, holder)).collect();
    locks.sort_by_key(|(number, holder)| (*number, *holder.as_bytes()));
    locks
}

#[test]
fn a_device_gets_what_it_needs() {
    let (_folder, storage) = a_and_b();
    let before = now();

    let given = storage.everything(&sam().caller()).unwrap();

    let locks = storage.test_locks(id(A));
    let own = locks
        .iter()
        .find(|(holder, ..)| *holder == id(SAM))
        .unwrap();
    // The key that Sam's coming in brought.
    assert_eq!(given.locks, [(2, own.2.clone())]);
    let ada_twice = [(1, ADA), (2, ADA), (2, SAM), (2, OPEN)];
    assert_eq!(
        locked_for(&storage, A),
        ada_twice.map(|(n, of)| (n, id(of)))
    );
    let look = sam().takes(given);
    let [open] = look.opened.roster.invitations()[..] else {
        panic!("{:?}", look.opened.roster.invitations())
    };
    assert_eq!(open.id, id(OPEN));
    // It was made a moment ago.
    let week = 7 * 24 * 3600;
    assert!((before + week - 600..=before + week).contains(&open.expires_at));
    let people = look.opened.roster.people();
    let person = |n, role, login| Person {
        id: id(n),
        role,
        login,
    };
    assert_eq!(
        people,
        [
            person(ADA, Role::Manager, true),
            person(SAM, Role::Member, true),
            person(KIM, Role::Member, false)
        ]
    );
    let names = [ADA, SAM, KIM].map(|member| look.name_of(member));
    assert_eq!(names, [Some("Ada"), Some("Sam"), Some("Kim")]);
    let zone = time_zone_of(&look.opened.household);
    assert_eq!(zone, Some("Europe/Paris"));
}

#[test]
fn someone_who_is_no_member_with_a_login_gets_nothing() {
    let (_folder, storage) = a_and_b();
    let honest = ada().looks(&storage);
    let (cancel, record) = (honest.cancel(OPEN), honest.away(KIM, true));
    let mended = Mended {
        older: vec![Older {
            number: 1,
            sealed_with: 2,
            sealed: vec![0; 73],
        }],
    };
    let before = all(&storage);

    // Kim has no login, Bo is of another household, and nobody has the last ones.
    for (household, member) in [(A, KIM), (A, BO), (A, UNKNOWN), (UNKNOWN, ADA), (0, 0)] {
        let caller = Caller {
            household: id(household),
            member: id(member),
        };
        let asked = [
            storage.everything(&caller).map(drop),
            storage.change(&caller, &cancel, now()),
            storage.write_record(&caller, &record),
            // Even what is there already.
            storage.write_record(&caller, &honest.everything.records[0]),
            storage.mend(&caller, &mended),
        ];
        for answer in asked {
            let refused = answer.unwrap_err();
            assert!(not_found(&refused), "{household:x} {member:x}: {refused:?}");
        }
    }
    assert!(all(&storage) == before);
    // It is fine from someone who is.
    storage.mend(&ada().caller(), &mended).unwrap();
}

#[test]
fn the_list_alone_decides_who_may_do_what() {
    let (_folder, storage) = only_a();
    let (ada, sam) = (ada(), sam());
    let forbidden = sam_as_manager(&storage).cancel(OPEN);
    // The tables say the opposite.
    storage
        .hold_database()
        .execute_batch("UPDATE member SET manager = 1 - manager WHERE account_id IS NOT NULL")
        .unwrap();

    refuses(&storage, &sam, &forbidden, |denied| {
        // Written for a list of its own.
        out_of_date(denied)
    });
    let time_zone = sam_as_manager(&storage).time_zone("Asia/Tokyo");
    let refused = storage.write_record(&sam.caller(), &time_zone);
    assert!(not_a_manager(&refused.unwrap_err()));
    ada.writes(&storage, |look| look.time_zone("Asia/Tokyo"));

    // The next change puts them right.
    ada.does(&storage, |look| look.cancel(OPEN));
    follows(&storage, &ada);
}

/// Sam's app after a change that made him believe that he is a manager.
fn sam_as_manager(storage: &Storage) -> Look {
    let promoted = ada().looks(storage).role(SAM, Role::Manager).entry;
    let mut look = sam().looks(storage);
    look.opened.roster.accept(&promoted).unwrap();
    look
}

#[test]
fn a_demoted_manager_is_refused_at_once() {
    let (_folder, storage) = only_a();
    let (ada, sam) = (ada(), sam());
    ada.does(&storage, |look| look.role(SAM, Role::Manager));
    let planned = ada.looks(&storage);
    sam.does(&storage, |look| look.role(ADA, Role::Member));

    let time_zone = storage.write_record(&ada.caller(), &planned.time_zone("Asia/Tokyo"));

    assert!(not_a_manager(&time_zone.unwrap_err()));
    refuses(
        &storage,
        &ada,
        &planned.role(SAM, Role::Member),
        out_of_date,
    );
}

/// Checks that the tables say what the list says, as `by` sees it.
fn follows(storage: &Storage, by: &Device) {
    let look = by.looks(storage);
    let roster = &look.opened.roster;
    let hex = |id: Id| id.to_string();
    let home = hex(roster.household());

    let members = rows(
        storage,
        &format!(
            "SELECT concat_ws(' ', lower(hex(id)), manager, account_id IS NOT NULL)
             FROM member WHERE household_id = x'{home}' ORDER BY id"
        ),
    );
    let mut people: Vec<_> = roster
        .people()
        .iter()
        .map(|person| {
            let manager = u8::from(person.role == Role::Manager);
            format!("{} {manager} {}", hex(person.id), u8::from(person.login))
        })
        .collect();
    people.sort();
    assert_eq!(members, people);

    let stored = rows(
        storage,
        &format!(
            "SELECT concat_ws(' ', lower(hex(id)), lower(hex(invited_by)),
                              lower(hex(ifnull(member_id, x''))))
             FROM invitation WHERE household_id = x'{home}' ORDER BY id"
        ),
    );
    let mut open: Vec<_> = roster
        .invitations()
        .iter()
        .map(|one| {
            format!(
                "{} {} {}",
                hex(one.id),
                hex(one.by),
                one.to.map_or(String::new(), hex)
            )
        })
        .collect();
    open.sort();
    assert_eq!(stored, open);

    // Whoever should have the present key has a lock of it, and nobody else has
    // any lock.
    let locks = locked_for(storage, by.household);
    let holders = holders(roster, now()).into_iter();
    let holders: Vec<Id> = holders.map(|(holder, _)| holder).collect();
    for holder in &holders {
        assert!(locks.contains(&(roster.key().number, *holder)), "{holder}");
    }
    assert!(locks.iter().all(|(_, holder)| holders.contains(holder)));
    // An account for each login, and no other.
    let logins = people.iter().filter(|person| person.ends_with(" 1"));
    let accounts = rows(
        storage,
        &format!(
            "SELECT user_name FROM account WHERE id NOT IN
             (SELECT account_id FROM member
              WHERE account_id IS NOT NULL AND household_id <> x'{home}')"
        ),
    );
    assert_eq!(accounts.len(), logins.count());
}

#[test]
fn the_tables_say_what_the_list_says_after_every_change() {
    let (_folder, storage) = only_a();
    let (ada, sam) = (ada(), sam());
    let does = |by: &Device, make: &dyn Fn(&Look) -> Submitted| {
        by.does(&storage, make);
        follows(&storage, by);
    };

    follows(&storage, &ada);
    does(&ada, &|look| look.add(NEW, "Lee"));
    does(&ada, &|look| look.role(SAM, Role::Manager));
    does(&sam, &|look| look.invite(LINK, Some(KIM)));
    does(&sam, &|look| look.invite(LINK + 1, Some(KIM)));
    // Kim gets a login, and her other invitation ends.
    let kim = sam.joins(&storage, [LINK, KIM], "kim");
    follows(&storage, &kim);
    does(&sam, &|look| look.invite(LINK + 2, None));
    does(&sam, &|look| look.invite(LINK + 3, Some(NEW)));
    does(&ada, &|look| look.cancel(OPEN));
    // Sam may have lost the links that he made.
    let new = new_keys_of(A, SAM);
    does(&ada, &|look| look.invite(LINK + 4, Some(NEW)));
    sam.does(&storage, |look| look.renew(new));
    let sam = Device { secret: new, ..sam };
    follows(&storage, &sam);
    does(&sam, &|look| look.invite(LINK + 5, None));
    // The links that are for Lee end with them, and later those made by Sam.
    does(&ada, &|look| look.remove(NEW));
    does(&sam, &|look| look.role(ADA, Role::Member));
    does(&sam, &|look| look.role(ADA, Role::Manager));
    does(&ada, &|look| look.forget(SAM));
    does(&ada, &|look| look.remove(KIM));

    assert_eq!(ada.looks(&storage).opened.roster.people().len(), 1);
}

/// Everything refused with this constraint.
fn assert_constraint(result: rusqlite::Result<usize>, constraint: &str) {
    let error = result.unwrap_err().to_string();
    assert!(error.contains(constraint), "{error}");
}

#[test]
fn a_manager_has_an_account() {
    let (_folder, storage) = only_a();

    let changed = storage
        .hold_database()
        .execute("UPDATE member SET manager = 1 WHERE account_id IS NULL", []);

    assert_constraint(changed, "CHECK constraint failed");
}

#[test]
fn no_row_points_into_another_household() {
    let (_folder, storage) = a_and_b();
    let run = |sql: &str, household: u8, member: u8| {
        let row = (id(household), id(member));
        let row = (row.0.as_bytes(), row.1.as_bytes());
        storage.hold_database().execute(sql, row)
    };
    let invited_by = "INSERT INTO invitation VALUES (?1, randomblob(16), NULL, ?2, 0)";
    let invited = "INSERT INTO invitation
                   SELECT ?1, randomblob(16), ?2, id, 0 FROM member
                   WHERE household_id = ?1 AND manager = 1";
    let lock_for = "INSERT INTO key_lock VALUES (?1, 9, ?2, NULL, zeroblob(1169))";
    let lock_of = "INSERT INTO key_lock VALUES (?1, 9, NULL, ?2, zeroblob(1169))";
    // An account is of one member only.
    let account = "INSERT INTO member SELECT ?1, randomblob(16), account_id, 0
                   FROM member WHERE id = ?2";

    for (sql, own, other) in [
        (invited_by, ADA, BO),
        (invited, SAM, BO),
        (lock_for, KIM, BO),
        (lock_of, OPEN, THEIRS),
    ] {
        assert_eq!(run(sql, A, own), Ok(1), "{sql}");
        assert_constraint(run(sql, A, other), "FOREIGN KEY constraint failed");
    }
    assert_constraint(run(account, B, ADA), "UNIQUE constraint failed");
}

#[test]
fn the_tables_refuse_what_nothing_can_be() {
    let (_folder, storage) = only_a();
    let connection = storage.hold_database();
    let home = id(A).to_string();
    let zeros = id(0).to_string();
    let ada = id(ADA).to_string();
    // Rows are written into a household of zeros too, which could hold nothing.
    connection
        .execute(&format!("INSERT INTO household VALUES (x'{zeros}', 0)"), [])
        .unwrap();
    let member = |home: &str, id: &str| format!("member VALUES (x'{home}', x'{id}', NULL, 0)");
    let link = |id: &str| format!("invitation VALUES (x'{home}', x'{id}', NULL, x'{ada}', 0)");
    let entry = |home: &str, number, first, second| {
        format!(
            "roster_entry VALUES (x'{home}', {number}, x'01', zeroblob({first}),
                                  zeroblob({second}), 0)"
        )
    };
    let lock = |number, length| {
        format!("key_lock VALUES (x'{home}', {number}, x'{ada}', NULL, zeroblob({length}))")
    };
    let older = |home: &str, number, with, length| {
        format!("older_key VALUES (x'{home}', {number}, {with}, x'{ada}', zeroblob({length}))")
    };
    let record = |home: &str, slot: &str, version, key, length| {
        format!("record VALUES (x'{home}', x'{slot}', {version}, {key}, zeroblob({length}))")
    };
    let new = id(NEW).to_string();
    let no_holder = format!("key_lock VALUES (x'{home}', 9, NULL, NULL, zeroblob(1169))");
    let open = id(OPEN);
    let two_holders =
        format!("key_lock VALUES (x'{home}', 9, x'{ada}', x'{open}', zeroblob(1169))");

    for row in [
        member(&home, &new),
        link(&new),
        entry(&home, 90, 3373, 3373),
        lock(9, 1169),
        older(&home, 3, 4, 73),
        record(&home, &new, 1, 1, 8192),
        record(&home, &id(NEW + 1).to_string(), 1, 1, 32768),
    ] {
        let written = connection.execute(&format!("INSERT INTO {row}"), []);
        assert_eq!(written, Ok(1), "{row}");
    }
    let short = &new[2..];
    for row in [
        member(&home, &zeros),
        member(&zeros, &new),
        member(&home, short),
        link(&zeros),
        link(short),
        entry(&zeros, 1, 3373, 3373),
        entry(&home, 0, 3373, 3373),
        entry(&home, 91, 3372, 3373),
        entry(&home, 91, 3373, 3374),
        lock(0, 1169),
        lock(10, 1168),
        no_holder,
        two_holders,
        older(&home, 3, 4, 73).replace(&ada, &zeros),
        older(&home, 3, 4, 73).replace(&ada, short),
        older(&zeros, 1, 2, 73),
        older(&home, 0, 2, 73),
        older(&home, 3, 3, 73),
        older(&home, 1, 3, 72),
        record(&zeros, &new, 1, 1, 8192),
        record(&home, &zeros, 1, 1, 8192),
        record(&home, short, 1, 1, 8192),
        record(&home, &open.to_string(), 0, 1, 8192),
        record(&home, &open.to_string(), 1, 0, 8192),
        record(&home, &open.to_string(), 1, 1, 0),
        record(&home, &open.to_string(), 1, 1, 8193),
        record(&home, &open.to_string(), 1, 1, 40960),
    ] {
        let refused = connection.execute(&format!("INSERT INTO {row}"), []);
        let error = refused.expect_err(&row).to_string();
        assert!(error.contains("CHECK constraint failed"), "{row}: {error}");
    }
}

#[test]
fn a_removal_deletes_what_was_the_members_and_keeps_the_rest() {
    let (_folder, storage) = a_and_b();
    let (ada, sam) = (ada(), sam());
    ada.does(&storage, |look| look.role(SAM, Role::Manager));
    sam.does(&storage, |look| look.invite(LINK, Some(KIM)));
    // The first removal gives everyone a second lock.
    ada.does(&storage, |look| look.add(NEW, "Lee"));
    ada.does(&storage, |look| look.remove(NEW));
    let theirs = storage.everything_stored(Some(id(B)));
    let accounts = |storage: &Storage| rows(storage, "SELECT user_name FROM account ORDER BY 1");
    assert_eq!(accounts(&storage), ["ada", "bo", "cleo", "sam", "twin"]);

    ada.does(&storage, |look| look.remove(SAM));

    assert_eq!(accounts(&storage), ["ada", "bo", "cleo", "twin"]);
    // The earlier locks of whoever is left are there, and all older keys.
    let both = [ADA, OPEN];
    let since = (2..=4).flat_map(|number| both.map(|holder| (number, id(holder))));
    let expected: Vec<_> = [(1, id(ADA))].into_iter().chain(since).collect();
    assert_eq!(locked_for(&storage, A), expected);
    let look = ada.looks(&storage);
    let older = look.everything.older.iter();
    let older: Vec<_> = older.map(|one| (one.number, one.sealed_with)).collect();
    assert_eq!(older, [(1, 2), (2, 3), (3, 4)]);
    // The names stay, for what they did.
    let names = [SAM, NEW, KIM].map(|member| look.name_of(member));
    assert_eq!(names, [Some("Sam"), Some("Lee"), Some("Kim")]);

    ada.does(&storage, |look| look.forget(KIM));

    let look = ada.looks(&storage);
    let names = [SAM, NEW, KIM].map(|member| look.name_of(member));
    assert_eq!(names, [Some("Sam"), Some("Lee"), None]);
    assert!(storage.everything_stored(Some(id(B))) == theirs);
}

#[test]
fn whoever_renews_their_keys_keeps_their_earlier_locks() {
    let (_folder, storage) = only_a();
    let new = new_keys_of(A, SAM);

    sam().does(&storage, |look| look.renew(new));

    // Another device of theirs may still need them.
    let locks = locked_for(&storage, A);
    for number in [2, 3] {
        assert!(locks.contains(&(number, id(SAM))), "{number}");
    }
    let sam = Device {
        secret: new,
        ..sam()
    };
    assert_eq!(sam.looks(&storage).name_of(ADA), Some("Ada"));
}

/// The files of the folder that hold one of these texts or bytes.
///
/// Windows refuses to read a file of which a part is locked, as in two files
/// of a running server. Neither can hold any: the lock file is empty, and
/// `-shm` is an index of page numbers.
fn files_with(folder: &Path, wanted: &[&[u8]]) -> Vec<String> {
    let index = format!("{}-shm", super::super::DATABASE);
    let locked = [super::super::LOCK, &index];
    fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap())
        .filter(|entry| !(cfg!(windows) && locked.iter().any(|name| entry.file_name() == *name)))
        .filter(|entry| {
            let content = fs::read(entry.path()).unwrap();
            wanted.iter().any(|wanted| {
                // The database splits long content over its pages.
                let piece = &wanted[..wanted.len().min(32)];
                content.windows(piece.len()).any(|part| part == piece)
            })
        })
        .map(|entry| entry.file_name().into_string().unwrap())
        .collect()
}

const NAME: &str = "bertille-longname";

/// Household A with one more member, whose user name is looked for.
fn with_bertille() -> (TempDir, Storage) {
    let (folder, storage) = only_a();
    ada().lets_in(&storage, [LINK, NEW], None, NAME);
    (folder, storage)
}

#[test]
fn a_removed_members_user_name_and_locks_are_in_no_file() {
    let (folder, storage) = with_bertille();
    let locks = storage.test_locks(id(A)).into_iter();
    let mut lock = locks.filter(|(holder, ..)| *holder == id(NEW));
    let (_, _, lock) = lock.next_back().unwrap();
    // The start of a lock is on the page of its row.
    let wanted = [NAME.as_bytes(), &lock];
    for wanted in wanted {
        assert!(!files_with(folder.path(), &[wanted]).is_empty());
    }
    let (log, _guard) = crate::log::captured::start("info");

    ada().does(&storage, |look| look.remove(NEW));

    assert_eq!(files_with(folder.path(), &wanted), Vec::<String>::new());
    assert_eq!(log.text(), "");
}

#[test]
fn a_forgotten_member_leaves_no_record_behind() {
    let (folder, storage) = only_a();
    let ada = ada();
    let mut versions = vec![];
    for away in [true, false, true] {
        ada.writes(&storage, |look| look.away(KIM, away));
        let records = ada.looks(&storage).everything.records;
        let mut kims = records.into_iter();
        versions.push(kims.find(|one| one.slot == Slot::Member(id(KIM))).unwrap());
    }
    let sealed: Vec<&[u8]> = versions.iter().map(|one| one.sealed.as_slice()).collect();
    // Also far from the start of the sealed bytes.
    let pieces: Vec<&[u8]> = sealed
        .iter()
        .flat_map(|sealed| sealed.as_chunks::<1024>().0)
        .map(|piece| piece.as_slice())
        .collect();
    assert!(!files_with(folder.path(), &sealed[2..]).is_empty());

    ada.does(&storage, |look| look.forget(KIM));

    assert_eq!(files_with(folder.path(), &pieces), Vec::<String>::new());
    assert_eq!(files_with(folder.path(), &sealed), Vec::<String>::new());
}

#[test]
fn a_cancelled_or_expired_link_leaves_no_lock_behind() {
    let (folder, storage) = only_a();
    let ada = ada();
    let locks = storage.test_locks(id(A)).into_iter();
    let (_, _, lock) = locks.last().unwrap();
    ada.does(&storage, |look| look.cancel(OPEN));
    assert_eq!(files_with(folder.path(), &[&lock]), Vec::<String>::new());

    let in_a_month = now() + 30 * 24 * 3600;
    ada.does(&storage, |look| look.invite(LINK, None));
    let locks = storage.test_locks(id(A)).into_iter();
    let (_, _, lock) = locks.last().unwrap();
    let role = ada.looks(&storage).role(SAM, Role::Manager);
    storage.change(&ada.caller(), &role, in_a_month).unwrap();
    assert_eq!(files_with(folder.path(), &[&lock]), Vec::<String>::new());

    // Whoever takes other keys closes the links that they made.
    ada.does(&storage, |look| look.invite(LINK + 1, None));
    let locks = storage.test_locks(id(A)).into_iter();
    let (_, _, lock) = locks.last().unwrap();
    ada.does(&storage, |look| look.renew(new_keys_of(A, ADA)));
    assert_eq!(files_with(folder.path(), &[&lock]), Vec::<String>::new());
}

/// Catches a checkpoint without a timeout of its own, not one with a long one.
#[test]
fn a_removal_does_not_wait_for_a_backup_that_is_reading() {
    let (folder, storage) = with_bertille();
    let removal = ada().looks(&storage).remove(NEW);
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

    change(&storage, &ada(), &removal).unwrap();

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
        log.contains("may still be in the data folder") && log.contains("every hour"),
        "{log}"
    );
    assert_eq!(log.lines().count(), 1, "{log}");
    assert!(!log.contains(NAME), "{log}");
    assert!(!log.contains(folder.path().to_str().unwrap()), "{log}");
    let name = [NAME.as_bytes()];
    assert!(!files_with(folder.path(), &name).is_empty());
    backup.execute_batch("COMMIT").unwrap();
    // With another connection open, closing leaves `-wal` as it is, as
    // when the server is killed.
    drop(storage);
    assert!(!files_with(folder.path(), &name).is_empty());

    let _storage = Storage::open(folder.path()).unwrap();

    assert_eq!(files_with(folder.path(), &name), Vec::<String>::new());
}

/// Nothing changes any more after a removal that a backup got in the way of.
#[test]
fn what_could_not_be_cleared_is_cleared_later() {
    let (folder, storage) = with_bertille();
    let backup = Connection::open(folder.path().join(super::super::DATABASE)).unwrap();
    backup
        .execute_batch("BEGIN; SELECT count(*) FROM account;")
        .unwrap();
    ada().does(&storage, |look| look.remove(NEW));
    backup.execute_batch("COMMIT").unwrap();
    let name = [NAME.as_bytes()];
    assert!(!files_with(folder.path(), &name).is_empty());

    storage.clear_the_past(now());

    assert_eq!(files_with(folder.path(), &name), Vec::<String>::new());
}

/// Nobody looks at the household or changes it any more.
#[test]
fn an_expired_link_goes_without_any_change() {
    let (folder, storage) = only_a();
    let expires_at = end_of_the_link(&storage);
    let locks = storage.test_locks(id(A)).into_iter();
    let mut lock = locks.filter(|(holder, ..)| *holder == id(OPEN));
    let (_, _, lock) = lock.next().unwrap();
    let there = || locked_for(&storage, A).contains(&(2, id(OPEN)));

    storage.clear_the_past(expires_at - 1);
    assert!(there());
    storage.clear_the_past(expires_at);

    assert!(!there());
    assert_eq!(files_with(folder.path(), &[&lock]), Vec::<String>::new());
}

/// The data as a server without the lock in memory would see it, so that
/// only the database keeps two changes apart.
fn beside(folder: &Path) -> Storage {
    let database = folder.join(super::super::DATABASE);
    let mut connection =
        super::super::connect(&database, OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
    super::super::configure(&connection).unwrap();
    // SQLite would sleep while it waits, and so let the other change finish all
    // of its work first, even in more than one transaction.
    connection.busy_handler(Some(does_not_sleep)).unwrap();
    Storage {
        connection: Mutex::new(connection),
        _lock: tempfile::tempfile().unwrap(),
    }
}

fn does_not_sleep(_: i32) -> bool {
    std::thread::yield_now();
    true
}

/// What two managers do at the same moment.
type AtOnce = [fn(&Look) -> Submitted; 2];

#[test]
fn of_two_changes_at_once_one_is_out_of_date() {
    let pairs: [AtOnce; 4] = [
        [
            |ada| ada.role(SAM, Role::Member),
            |sam| sam.role(ADA, Role::Member),
        ],
        [|ada| ada.remove(SAM), |sam| sam.role(ADA, Role::Member)],
        [|ada| ada.forget(SAM), |sam| sam.forget(ADA)],
        // Each with a record.
        [|ada| ada.add(NEW, "Lee"), |sam| sam.add(NEW + 1, "Max")],
    ];
    for (number, pair) in pairs.into_iter().enumerate() {
        for _ in 0..5 {
            only_one_is_stored(number, pair);
        }
    }
}

/// Ada and Sam, both managers, change the list at once.
fn only_one_is_stored(pair: usize, changes: AtOnce) {
    let (folder, storage) = only_a();
    let (ada, sam) = (ada(), sam());
    // One time for all, as the server stores it.
    let time = now();
    let change = |storage: &Storage, by: &Device, submitted: &Submitted| {
        storage.change(&by.caller(), submitted, time)
    };
    let promotion = ada.looks(&storage).role(SAM, Role::Manager);
    change(&storage, &ada, &promotion).unwrap();
    let other = beside(folder.path());
    storage
        .hold_database()
        .busy_handler(Some(does_not_sleep))
        .unwrap();
    let adas = changes[0](&ada.looks(&storage));
    let sams = changes[1](&sam.looks(&storage));
    let barrier = Barrier::new(2);
    let send = |storage: &Storage, by: &Device, submitted: &Submitted| {
        barrier.wait();
        change(storage, by, submitted)
    };

    let results = std::thread::scope(|scope| {
        let first = scope.spawn(|| send(&storage, &ada, &adas));
        let second = scope.spawn(|| send(&other, &sam, &sams));
        [first.join().unwrap(), second.join().unwrap()]
    });

    let (winner, stored) = match &results {
        [Ok(()), Err(Denied::OutOfDate)] => (ada, &adas),
        // Removed by the other in the meantime.
        [Ok(()), Err(Denied::NotFound)] if !adas.older.is_empty() => (ada, &adas),
        [Err(Denied::OutOfDate), Ok(())] => (sam, &sams),
        [Err(Denied::NotFound), Ok(())] if !sams.older.is_empty() => (sam, &sams),
        _ => panic!("pair {pair}: {results:?}"),
    };
    let look = winner.looks(&storage);
    assert_eq!(look.everything.entries.last(), Some(&stored.entry));
    follows(&storage, &winner);
    // As if the other had never been sent.
    let (_folder, alone) = only_a();
    change(&alone, &ada, &promotion).unwrap();
    change(&alone, &winner, stored).unwrap();
    assert!(all(&storage) == all(&alone), "pair {pair}");
}

/// The same for two records in the same place.
#[test]
fn of_two_records_at_once_one_is_out_of_date() {
    for _ in 0..5 {
        let (folder, storage) = only_a();
        let (ada, sam) = (ada(), sam());
        let other = beside(folder.path());
        storage
            .hold_database()
            .busy_handler(Some(does_not_sleep))
            .unwrap();
        let away = ada.looks(&storage).away(SAM, true);
        let name = sam.looks(&storage).name(SAM, "Samuel");
        let barrier = Barrier::new(2);
        let send = |storage: &Storage, by: &Device, record: &SealedRecord| {
            barrier.wait();
            storage.write_record(&by.caller(), record)
        };

        let results = std::thread::scope(|scope| {
            let first = scope.spawn(|| send(&storage, &ada, &away));
            let second = scope.spawn(|| send(&other, &sam, &name));
            [first.join().unwrap(), second.join().unwrap()]
        });

        let stored = match results {
            [Ok(()), Err(Denied::OutOfDate)] => &away,
            [Err(Denied::OutOfDate), Ok(())] => &name,
            _ => panic!("{results:?}"),
        };
        assert!(ada.looks(&storage).everything.records.contains(stored));
    }
}

const HOUR: i64 = 3600;
const DAY: i64 = 24 * HOUR;

/// Puts so many members into the list as if their entries had been sent at `at`.
fn adds_before(storage: &Storage, by: &Device, at: i64, count: u32) {
    let mut roster = by.looks(storage).opened.roster;
    let first = roster.number() + 1;
    let entries = (first..first + count).map(|number| {
        let member = Id::from_bytes((u128::from(number) << 64 | 1).to_be_bytes());
        let entry = Entry {
            household: id(A),
            number,
            previous: roster.place().fingerprint,
            by: id(by.member),
            change: RosterChange::Add { member },
            key: None,
        };
        let entry = forge(&entry, by.secret);
        roster.accept(&entry).unwrap();
        entry
    });
    let entries: Vec<_> = entries.collect();
    storage.put_test_entries(id(A), first, &entries, at);
}

/// All entries came at `at`.
fn date_all(storage: &Storage, at: i64) {
    let connection = storage.hold_database();
    connection
        .execute("UPDATE roster_entry SET received_at = ?1", [at])
        .unwrap();
}

fn too_many(denied: &Denied) -> bool {
    matches!(denied, Denied::TooMany)
}

/// A plain member can do nothing to the list but this, and each time everyone gets a
/// new household key. The list is never shortened.
#[test]
fn nobody_renews_their_keys_without_end() {
    let (_folder, storage) = only_a();
    let start = now();
    date_all(&storage, start - 400 * DAY);
    let mut sam = sam();
    let mut renews = |at: i64| {
        let new: &'static _ = Box::leak(Box::new(MemberSecret::random(&mut rng())));
        let renewal = sam.looks(&storage).renew(new);
        let answer = storage.change(&sam.caller(), &renewal, at);
        if answer.is_ok() {
            sam.secret = new;
        }
        answer.map(|()| renewal)
    };

    for _ in 0..4 {
        renews(start).unwrap();
    }
    let fifth = renews(start).unwrap();
    // Sent again, it is no other one.
    let again = Caller {
        household: id(A),
        member: id(SAM),
    };
    storage.change(&again, &fifth, start).unwrap();
    assert!(too_many(&renews(start + DAY - 1).unwrap_err()));
    renews(start + DAY).unwrap();
    // It is for each member: Ada still can.
    ada().does(&storage, |look| look.renew(new_keys_of(A, ADA)));
    // 30 in a year: 24 more, of which the last are refused whatever the day.
    let mut at = start + DAY;
    for _ in 0..24 {
        at += 6 * HOUR;
        renews(at).unwrap();
    }
    assert!(too_many(&renews(at + 9 * DAY).unwrap_err()));
    assert!(too_many(&renews(start + 365 * DAY - 1).unwrap_err()));
    renews(start + 365 * DAY).unwrap();
}

/// Someone may have lost a device. A manager who does harm must not keep them from
/// shutting it out, not even after being removed.
#[test]
fn a_manager_who_uses_up_the_limit_keeps_nobody_from_renewing_their_keys() {
    let (_folder, storage) = only_a();
    let (ada, sam) = (ada(), sam());
    let lee = ada.lets_in(&storage, [LINK, NEW], None, "lee");
    date_all(&storage, now() - 400 * DAY);
    ada.does(&storage, |look| look.role(SAM, Role::Manager));
    adds_before(&storage, &sam, now() - HOUR, 99);
    refuses(
        &storage,
        &sam,
        &sam.looks(&storage).add(UNKNOWN, "Max"),
        too_many,
    );
    ada.does(&storage, |look| look.remove(SAM));

    // A manager, and a plain member.
    for device in [ada, lee] {
        let new = new_keys_of(A, device.member);
        let renewal = device.looks(&storage).renew(new);
        change(&storage, &device, &renewal).unwrap();
    }
}

#[test]
fn a_household_does_not_grow_without_end_but_can_always_close_things() {
    let (_folder, storage) = only_a();
    let (ada, sam) = (ada(), sam());
    date_all(&storage, now() - 400 * DAY);
    ada.does(&storage, |look| look.role(SAM, Role::Manager));
    adds_before(&storage, &ada, now() - HOUR, 97);
    ada.does(&storage, |look| look.invite(LINK, None));
    // It closes something, so it takes the place of nothing.
    ada.does(&storage, |look| look.cancel(OPEN));
    // Nor is this counted here.
    let new = new_keys_of(A, SAM);
    sam.does(&storage, |look| look.renew(new));
    let sam = Device { secret: new, ..sam };
    // The last of 100, by whoever.
    sam.does(&storage, |look| look.add(NEW, "Lee"));

    let look = ada.looks(&storage);
    for more in [look.add(UNKNOWN, "Max"), look.invite(LINK + 1, None)] {
        refuses(&storage, &ada, &more, too_many);
    }
    // What closes something is never refused, and is not counted.
    change(&storage, &ada, &look.role(SAM, Role::Member)).unwrap();
    let again = ada.looks(&storage).role(SAM, Role::Manager);
    refuses(&storage, &ada, &again, too_many);
    ada.joins(&storage, [LINK, UNKNOWN], "lou");
    ada.does(&storage, |look| look.remove(UNKNOWN));
    ada.does(&storage, |look| look.forget(SAM));
}

/// The server alone reads this list, as it checks no signature twice: the entries have
/// a false one, or the test would take seconds.
#[test]
fn a_household_does_not_grow_by_more_than_1000_in_a_year() {
    let (_folder, storage) = only_a();
    let start = now();
    date_all(&storage, start - 400 * DAY);
    let look = ada().looks(&storage);
    let mut next = look.role(SAM, Role::Manager).entry.read().unwrap();
    let first = next.number;
    let mut entries = Vec::new();
    let false_one = look.everything.entries[0].clone();
    for number in first..first + 1000 {
        let member = Id::from_bytes((u128::from(number) << 64 | 1).to_be_bytes());
        next.change = RosterChange::Add { member };
        let entry = SignedEntry {
            entry: postcard::to_extend(&next, vec![1]).unwrap(),
            ..false_one.clone()
        };
        next.number += 1;
        next.previous = fingerprint("ritournelle/v1/roster-entry-name", &entry.entry);
        entries.push(entry);
    }
    storage.put_test_entries(id(A), first, &entries, start);
    next.change = RosterChange::ChangeRole {
        of: id(SAM),
        to: Role::Manager,
    };
    let one_more = alone(forge(&next, ada().secret));

    let sent = |at| storage.change(&ada().caller(), &one_more, at);
    assert!(too_many(&sent(start + 365 * DAY - 1).unwrap_err()));
    sent(start + 365 * DAY).unwrap();
}

/// The clock of the server was wrong once, and right again since.
#[test]
fn entries_from_the_future_do_not_count() {
    let (_folder, storage) = only_a();
    adds_before(&storage, &ada(), now() + 1000 * DAY, 100);

    ada().does(&storage, |look| look.add(NEW, "Lee"));
}

#[test]
fn a_change_that_cannot_be_stored_whole_is_not_stored_at_all() {
    // Each table that a change writes to, with a change that does.
    let removal: fn(&Look) -> Submitted = |look| look.forget(SAM);
    let addition: fn(&Look) -> Submitted = |look| look.add(NEW, "Lee");
    for (fails, make) in [
        ("INSERT ON roster_entry", removal),
        ("DELETE ON member", removal),
        ("DELETE ON account", removal),
        ("INSERT ON key_lock", removal),
        ("INSERT ON older_key", removal),
        ("DELETE ON record", removal),
        ("INSERT ON member", addition),
        ("INSERT ON record", addition),
    ] {
        let (_folder, storage) = only_a();
        let submitted = make(&ada().looks(&storage));
        let trigger =
            format!("CREATE TRIGGER refuse AFTER {fails} BEGIN SELECT RAISE(ABORT, 'no'); END");
        storage.hold_database().execute_batch(&trigger).unwrap();

        refuses(&storage, &ada(), &submitted, |denied| {
            matches!(denied, Denied::Failed(_))
        });

        // Without the failure it is taken.
        let mend = "DROP TRIGGER refuse";
        storage.hold_database().execute_batch(mend).unwrap();
        change(&storage, &ada(), &submitted).unwrap();
    }
}

#[test]
fn a_look_at_everything_is_of_one_moment() {
    let (folder, storage) = only_a();
    let other = beside(folder.path());
    let (ada, sam) = (ada(), sam());
    let before = storage.everything(&sam.caller()).unwrap();
    // A new household key comes just before the locks are read. SQLite asks this
    // as it prepares each question.
    let removal = ada.looks(&storage).remove(KIM);
    let mut waiting = Some(removal.clone());
    let meanwhile = move |asked: AuthContext<'_>| {
        if let AuthAction::Read {
            table_name: "key_lock",
            ..
        } = asked.action
            && let Some(removal) = waiting.take()
        {
            change(&other, &ada, &removal).unwrap();
        }
        Authorization::Allow
    };
    storage.hold_database().authorizer(Some(meanwhile)).unwrap();

    let during = storage.everything(&sam.caller()).unwrap();
    let after = storage.everything(&sam.caller()).unwrap();

    assert!(during == before);
    assert_eq!(after.entries.last(), Some(&removal.entry));
    assert_eq!(after.locks.len(), 2);
}

/// When the open link of household A ends.
fn end_of_the_link(storage: &Storage) -> i64 {
    ada().looks(storage).opened.roster.invitations()[0].expires_at
}

fn locks_for_the_link(submitted: &Submitted) -> bool {
    submitted
        .locks
        .iter()
        .any(|(holder, _)| *holder == id(OPEN))
}

#[test]
fn an_expired_link_gets_no_new_key() {
    let (_folder, storage) = a_and_b();
    let ada = ada();
    let theirs = storage.everything_stored(Some(id(B)));
    let expires_at = end_of_the_link(&storage);
    let mut look = ada.looks(&storage);

    // A device tells by its own clock.
    look.now = expires_at;
    assert!(!locks_for_the_link(&look.remove(SAM)));
    look.now = expires_at - 1;
    let removal = look.remove(SAM);
    assert!(locks_for_the_link(&removal));

    // By that of the server it has expired since: the change is taken, not the lock.
    storage.change(&ada.caller(), &removal, expires_at).unwrap();

    // It is gone with its earlier locks, only in this household, though the list has
    // it.
    assert_eq!(locked_for(&storage, A), [1, 2, 3].map(|n| (n, id(ADA))));
    assert!(storage.everything_stored(Some(id(B))) == theirs);
    let look = ada.looks(&storage);
    assert_eq!(look.opened.roster.invitations().len(), 1);
    // A manager can still close it there. By now those of the other household have
    // expired too, but this is not for Ada to change.
    let in_a_month = expires_at + 30 * 24 * 3600;
    let cancel = look.cancel(OPEN);
    storage.change(&ada.caller(), &cancel, in_a_month).unwrap();
    follows(&storage, &ada);
    assert!(storage.everything_stored(Some(id(B))) == theirs);
}

/// The clock of the device may be ahead of that of the server, by an hour at most.
#[test]
fn a_link_that_is_left_out_has_an_hour_left_at_most() {
    let (_folder, storage) = only_a();
    let expires_at = end_of_the_link(&storage);
    let mut look = ada().looks(&storage);
    look.now = expires_at;
    let without = look.remove(SAM);
    let before = all(&storage);

    // To look again would not help: the list is the right one.
    let refused = storage.change(&ada().caller(), &without, expires_at - 3601);
    assert!(wrong_time(&refused.unwrap_err()));
    assert!(all(&storage) == before);
    let taken = storage.change(&ada().caller(), &without, expires_at - 3600);
    taken.unwrap();
}

/// Only a device whose list was the right one is told that its clock is wrong.
#[test]
fn a_device_that_has_not_seen_an_invitation_is_told_to_look_again() {
    let (_folder, storage) = only_a();
    let ada = ada();
    ada.does(&storage, |look| look.role(SAM, Role::Manager));
    let mut before = ada.looks(&storage);
    let honest = before.remove(KIM);
    // One whose clock is wrong as well.
    before.now = end_of_the_link(&storage);
    let with_a_wrong_clock = before.remove(KIM);
    sam().does(&storage, |look| look.invite(LINK, None));

    for removal in [honest, with_a_wrong_clock] {
        refuses(&storage, &ada, &removal, out_of_date);
    }
    ada.does(&storage, |look| look.remove(KIM));
}

#[test]
fn an_expired_link_lets_nobody_in() {
    let (_folder, storage) = only_a();
    let expires_at = end_of_the_link(&storage);
    let before = all(&storage);
    let joins = |now| ada().tries_to_join(&storage, [OPEN, NEW], "lee", now);

    let refused = joins(expires_at).map(drop);
    assert!(not_found(&refused.unwrap_err()));
    assert!(all(&storage) == before);
    joins(expires_at - 1).map(drop).unwrap();
}

#[test]
fn a_link_ends_within_7_days_by_the_clock_of_the_server() {
    let (_folder, storage) = only_a();
    let mut look = ada().looks(&storage);
    let time = now();
    let (hour, week) = (3600, 7 * 24 * 3600);
    let before = all(&storage);
    let mut invites = |by_the_device: i64| {
        look.now = by_the_device;
        storage.change(&ada().caller(), &look.invite(LINK, None), time)
    };

    // The clock of the device is a year, or a little too much, ahead or behind.
    for wrong in [time + 52 * week, time + hour + 1, time - week, 0] {
        let refused = invites(wrong).unwrap_err();
        assert!(wrong_time(&refused), "{refused:?}");
    }
    assert!(all(&storage) == before);
    invites(time + hour).unwrap();
}

#[test]
fn a_manager_cancels_an_open_invitation_and_no_other() {
    let (_folder, storage) = a_and_b();
    let sams = sam_as_manager(&storage).cancel(OPEN);
    refuses(&storage, &sam(), &sams, out_of_date);

    ada().does(&storage, |look| look.cancel(OPEN));

    let look = ada().looks(&storage);
    assert!(look.opened.roster.invitations().is_empty());
    let expected = [(1, ADA), (2, ADA), (2, SAM), (3, ADA), (3, SAM)];
    assert_eq!(locked_for(&storage, A), expected.map(|(n, of)| (n, id(of))));
    // Neither a second time nor one that never was.
    for closed in [OPEN, THEIRS] {
        let mut entry = look.role(SAM, Role::Manager).entry.read().unwrap();
        entry.change = RosterChange::CancelInvitation {
            invitation: id(closed),
        };
        entry.key = look.remove(SAM).entry.read().unwrap().key;
        let cancel = alone(forge(&entry, ada().secret));
        refuses(&storage, &ada(), &cancel, broken);
    }
}

#[test]
fn expired_invitations_are_deleted_at_the_start() {
    let (folder, storage) = a_and_b();
    let ada = ada();
    ada.does(&storage, |look| look.invite(LINK, None));
    let open = id(OPEN);
    storage
        .hold_database()
        .execute_batch(&format!(
            "UPDATE invitation SET expires_at = 1 WHERE id = x'{open}'"
        ))
        .unwrap();
    drop(storage);

    let storage = Storage::open(folder.path()).unwrap();

    let left = rows(
        &storage,
        "SELECT lower(hex(id)) FROM invitation ORDER BY id",
    );
    assert_eq!(left, [id(THEIRS), id(LINK)].map(|id| id.to_string()));
    let locks = locked_for(&storage, A);
    let expected = [(1, ADA), (2, ADA), (2, SAM), (2, LINK)];
    assert_eq!(locks, expected.map(|(n, of)| (n, id(of))));
}

#[test]
fn a_server_starts_when_expired_invitations_cannot_be_deleted() {
    let (folder, storage) = only_a();
    storage
        .hold_database()
        .execute_batch(
            "UPDATE invitation SET expires_at = 1;
             CREATE TRIGGER refuse BEFORE DELETE ON invitation
             BEGIN SELECT RAISE(ABORT, 'secret of ada'); END",
        )
        .unwrap();
    drop(storage);
    let (log, _guard) = crate::log::captured::start("info");

    let storage = Storage::open(folder.path()).unwrap();

    ada().looks(&storage);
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
fn a_repeated_change_is_accepted_once() {
    let (_folder, storage) = only_a();
    let (ada, sam) = (ada(), sam());
    let look = ada.looks(&storage);
    let (removal, other) = (look.forget(SAM), look.forget(SAM));
    let kims = look.away(KIM, true);

    change(&storage, &ada, &removal).unwrap();
    let after = all(&storage);
    change(&storage, &ada, &removal).unwrap();
    // Even with other things beside it, which are not looked at.
    let mut stripped = removal.clone();
    stripped.locks.clear();
    change(&storage, &ada, &stripped).unwrap();
    assert!(all(&storage) == after);
    // The same entry with another signature, and another entry with this number.
    let mut signed_again = removal.clone();
    signed_again.entry.signature = other.entry.signature.clone();
    refuses(&storage, &ada, &signed_again, out_of_date);
    refuses(&storage, &ada, &other, out_of_date);
    refuses(&storage, &sam, &removal, not_found);

    // Later than others too.
    ada.does(&storage, |look| look.add(NEW, "Lee"));
    let after = all(&storage);
    change(&storage, &ada, &removal).unwrap();
    assert!(all(&storage) == after);

    // Sealed with the key of before, so it is no longer taken.
    let refused = storage.write_record(&ada.caller(), &kims);
    assert!(out_of_date(&refused.unwrap_err()));
}

#[test]
fn a_repeated_record_is_accepted_once() {
    let (_folder, storage) = only_a();
    let look = ada().looks(&storage);
    let caller = ada().caller();
    let (first, other) = (look.away(KIM, true), look.away(KIM, true));

    storage.write_record(&caller, &first).unwrap();
    let after = all(&storage);
    storage.write_record(&caller, &first).unwrap();
    // Sealed again, so with other bytes.
    let refused = storage.write_record(&caller, &other);

    assert!(out_of_date(&refused.unwrap_err()));
    assert!(all(&storage) == after);

    // The key has changed, and the answer to the first is still missing.
    ada().does(&storage, |look| look.remove(SAM));
    let after = all(&storage);
    storage.write_record(&caller, &first).unwrap();
    assert!(all(&storage) == after);
}

#[test]
fn a_record_is_taken_only_as_the_next_one() {
    let (_folder, storage) = only_a();
    let look = ada().looks(&storage);
    let caller = ada().caller();
    let right = look.away(KIM, true);
    let before = all(&storage);
    let changed = |change: fn(&mut SealedRecord)| {
        let mut record = right.clone();
        change(&mut record);
        let refused = storage.write_record(&caller, &record);
        assert!(all(&storage) == before);
        refused.unwrap_err()
    };

    assert_eq!((right.version, right.key), (2, 2));
    assert!(out_of_date(&changed(|record| record.version = 1)));
    assert!(out_of_date(&changed(|record| record.version = 3)));
    assert!(out_of_date(&changed(|record| record.key = 1)));
    assert!(out_of_date(&changed(|record| record.key = 3)));
    assert!(broken(&changed(|record| record.sealed.push(0))));
    assert!(broken(&changed(|record| record.sealed.clear())));
    // Someone who is not in the list, or not any more, has no record to write.
    assert!(not_found(&changed(|record| {
        record.slot = Slot::Member(id(UNKNOWN));
    })));
    storage.write_record(&caller, &right).unwrap();
    ada().does(&storage, |look| look.remove(KIM));
    let mut next = right.clone();
    (next.version, next.key) = (3, 3);
    let refused = storage.write_record(&caller, &next);
    assert!(not_found(&refused.unwrap_err()));
}

#[test]
fn a_member_who_spoils_the_household_key_can_be_removed() {
    let (_folder, storage) = only_a();
    let (ada, sam) = (ada(), sam());
    // Sam's app makes a new key, which the list announces. It locks another for
    // Ada and the open link, and does not seal the key before.
    let mut spoilt = sam.looks(&storage).renew(new_keys_of(A, SAM));
    for (holder, locked) in &mut spoilt.locks {
        if *holder != id(SAM) {
            *locked = vec![1; keys::LOCK];
        }
    }
    spoilt.older[0].sealed.fill(1);
    // The server cannot tell.
    change(&storage, &sam, &spoilt).unwrap();

    let look = ada.looks(&storage);
    assert_eq!(look.opened.keys.newest().number(), 2);
    assert_eq!(look.opened.roster.key().number, 3);
    assert!(look.opened.lacks_present_key);
    assert_eq!(look.name_of(KIM), Some("Kim"));
    ada.does(&storage, |look| look.remove(SAM));

    let look = ada.looks(&storage);
    assert_eq!(look.opened.keys.newest().number(), 4);
    let names = [ADA, SAM, KIM].map(|member| look.name_of(member));
    assert_eq!(names, [Some("Ada"), Some("Sam"), Some("Kim")]);
    assert_eq!(look.opened.household.ignored, []);
    ada.writes(&storage, |look| look.away(KIM, true));
    // Whoever comes in later reads the same.
    let kim = ada.lets_in(&storage, [LINK, KIM], Some(KIM), "kim");
    assert_eq!(kim.looks(&storage).name_of(ADA), Some("Ada"));
}

/// What Sam's changed app makes false when it brings a new household key.
#[derive(Clone, Copy, Debug)]
enum Spoils {
    /// The list announces a key that nobody has.
    Notice,
    /// Everyone else gets nothing that opens.
    Locks,
    /// The new key is good, but does not lead to those before it.
    Older,
}

/// The server takes it: it cannot tell.
fn sam_spoils(storage: &Storage, what: Spoils) {
    let new = new_keys_of(A, SAM);
    let mut spoilt = sam().looks(storage).renew(new);
    match what {
        Spoils::Notice => {
            let mut entry = spoilt.entry.read().unwrap();
            entry.key.as_mut().unwrap().fingerprint = [7; 32];
            spoilt.entry = forge_renewal(&entry, sam().secret, new);
        }
        Spoils::Locks => {
            let others = spoilt.locks.iter_mut();
            let others = others.filter(|(holder, _)| *holder != id(SAM));
            others.for_each(|(_, locked)| locked.fill(1));
        }
        Spoils::Older => spoilt.older[0].sealed.fill(1),
    }
    change(storage, &sam(), &spoilt).unwrap();
}

#[test]
fn nobody_cuts_a_household_off_from_its_past() {
    for what in [Spoils::Notice, Spoils::Locks, Spoils::Older] {
        let (_folder, storage) = only_a();
        let reads_all = |by: &Device, who: &str| {
            let look = by.looks(&storage);
            let names = [ADA, KIM].map(|member| look.name_of(member));
            assert_eq!(names, [Some("Ada"), Some("Kim")], "{what:?}, {who}");
        };
        let ada = ada();
        // Someone who has a login and does nothing.
        let lee = ada.lets_in(&storage, [LINK, NEW], None, "lee");

        sam_spoils(&storage, what);
        reads_all(&ada, "who was there");

        // With their other keys, Ada's device opens none of her earlier locks.
        let new = new_keys_of(A, ADA);
        ada.does(&storage, |look| look.renew(new));
        let ada = Device { secret: new, ..ada };
        reads_all(&ada, "who renewed their keys");
        reads_all(&lee, "who did nothing");

        let max = ada.lets_in(&storage, [LINK + 1, NEW + 5], None, "max");
        reads_all(&max, "who came later");
    }
}

/// Whether a link that was closed opens what is written afterwards, for someone who
/// kept a copy of all that the server had before.
fn still_opens(storage: &Storage, link: u8, copy: &[(Id, u32, Vec<u8>)]) -> bool {
    let present = *ada().looks(storage).opened.roster.key();
    let with = link_of(A, link).receiving();
    copy.iter().any(|(_, _, locked)| {
        keys::HouseholdKey::unlock(id(A), id(link), with, locked, &present).is_ok()
    })
}

#[test]
fn a_closed_link_opens_nothing_new() {
    // Cancelled, used, and that of a manager who lost the role.
    let closings: [fn(&Storage); 3] = [
        |storage| ada().does(storage, |look| look.cancel(OPEN)),
        |storage| {
            ada().joins(storage, [OPEN, NEW], "lee");
        },
        |storage| {
            ada().does(storage, |look| look.role(SAM, Role::Manager));
            sam().does(storage, |look| look.role(ADA, Role::Member));
        },
    ];
    for (number, close) in closings.into_iter().enumerate() {
        let (_folder, storage) = only_a();
        let copy = storage.test_locks(id(A));
        assert!(still_opens(&storage, OPEN, &copy));

        close(&storage);

        let open = ada().looks(&storage).opened.roster.invitations().len();
        assert_eq!(open, 0, "{number}: open in the list");
        assert!(!still_opens(&storage, OPEN, &copy), "{number}");
    }
}

/// Whoever comes in after Sam's false key becomes a manager and removes everyone who
/// had the keys of before.
#[test]
fn what_someone_spoilt_is_mended_before_the_last_who_could_goes() {
    let (_folder, storage) = only_a();
    let ada = ada();
    sam_spoils(&storage, Spoils::Older);
    let lee = ada.lets_in(&storage, [LINK, NEW], None, "lee");
    ada.does(&storage, |look| look.role(NEW, Role::Manager));
    let names = |look: &Look| [ADA, KIM].map(|member| look.name_of(member).is_some());

    // Sam's app does what it can to come first.
    let mut false_one = ada.looks(&storage).opened.mend(&mut rng()).unwrap();
    false_one.older[0].sealed.fill(1);
    storage.mend(&sam_after(), &false_one).unwrap();
    assert_eq!(names(&lee.looks(&storage)), [false; 2]);
    assert!(ada.mends(&storage));

    assert_eq!(names(&lee.looks(&storage)), [true; 2]);
    assert!(!ada.mends(&storage));
    lee.does(&storage, |look| look.remove(SAM));
    lee.does(&storage, |look| look.remove(ADA));
    assert_eq!(names(&lee.looks(&storage)), [true; 2]);
}

/// Sam is the same member with his other keys.
fn sam_after() -> Caller {
    sam().caller()
}

/// The older keys that are there: which, sealed with which, and by whom.
fn older_keys_by(storage: &Storage) -> Vec<String> {
    let query = "SELECT concat_ws(' ', number, sealed_with, lower(hex(sent_by)))
                 FROM older_key ORDER BY sealed_with, number, sent_by";
    rows(storage, query)
}

/// Two devices of Ada see at the same moment that there is something to mend. Both are
/// honest, so the second is told to look again, and then has nothing to do.
#[test]
fn of_two_devices_that_mend_at_once_one_is_out_of_date() {
    let (_folder, storage) = only_a();
    sam_spoils(&storage, Spoils::Older);
    let look = || ada().looks(&storage).opened.mend(&mut rng()).unwrap();
    let (first, second) = (look(), look());

    storage.mend(&ada().caller(), &first).unwrap();
    let before = all(&storage);
    let refused = storage.mend(&ada().caller(), &second);

    assert!(out_of_date(&refused.unwrap_err()));
    assert!(all(&storage) == before);
    assert!(!ada().mends(&storage));
}

#[test]
fn each_member_sends_an_older_key_once() {
    let (_folder, storage) = only_a();
    let (ada, sam) = (ada().caller(), sam().caller());
    let with = |byte| Mended {
        older: vec![Older {
            number: 1,
            sealed_with: 2,
            sealed: vec![byte; 73],
        }],
    };
    // Sam brought key 2, and sealed key 1 with it.
    assert_eq!(older_keys_by(&storage), [format!("1 2 {}", id(SAM))]);
    let answer = storage.mend(&sam, &with(1));
    assert!(out_of_date(&answer.unwrap_err()));

    storage.mend(&ada, &with(1)).unwrap();
    let both = [id(ADA), id(SAM)].map(|by| format!("1 2 {by}"));
    assert_eq!(older_keys_by(&storage), both);

    let before = all(&storage);
    // The same again, for a device that did not get the answer, and another one.
    storage.mend(&ada, &with(1)).unwrap();
    let answer = storage.mend(&ada, &with(2));
    assert!(out_of_date(&answer.unwrap_err()));
    assert!(all(&storage) == before);

    // Also after another key came, and who sent it is gone.
    crate::devices::ada().does(&storage, |look| look.remove(SAM));
    storage.mend(&ada, &with(1)).unwrap();
    let answer = storage.mend(&ada, &with(2));
    assert!(out_of_date(&answer.unwrap_err()));
    assert!(older_keys_by(&storage).starts_with(&both));
    assert!(not_found(&storage.mend(&sam, &with(1)).unwrap_err()));
}

#[test]
fn an_open_link_gives_the_new_key_after_a_removal() {
    let (_folder, storage) = only_a();
    ada().does(&storage, |look| look.remove(SAM));

    let look = ada().looks(&storage);

    let locks = storage.test_locks(id(A));
    let of_the_link = locks
        .iter()
        .find(|(holder, number, _)| (*holder, *number) == (id(OPEN), 3));
    let (_, _, locked) = of_the_link.unwrap();
    let with = link_of(A, OPEN).receiving();
    let present = look.opened.roster.key();
    let key = keys::HouseholdKey::unlock(id(A), id(OPEN), with, locked, present);
    assert_eq!(key.unwrap().number(), 3);
}

#[test]
fn a_damaged_list_is_not_taken_for_an_empty_one() {
    let (_folder, storage) = only_a();
    let removal = ada().looks(&storage).remove(SAM);
    storage
        .hold_database()
        .execute_batch("UPDATE roster_entry SET content = x'0102' WHERE number = 2")
        .unwrap();

    refuses(&storage, &ada(), &removal, |denied| {
        matches!(denied, Denied::BadList)
    });
    let refused = storage.everything(&ada().caller());
    assert!(matches!(refused, Err(Denied::BadList)));
}
