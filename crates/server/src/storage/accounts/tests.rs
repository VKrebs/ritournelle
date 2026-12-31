//! The tests of `accounts`.

use std::time::Instant;

use ritournelle_core::Role;
use ritournelle_core::record::SealedRecord;
use ritournelle_core::roster::SignedEntry;
use ritournelle_core::wire::Submitted;

use super::*;
use crate::devices::{
    self, A, ADA, B, Device, KIM, NEW, SAM, WORK, a_and_b, ada, device_of, files_with, id, lock_of,
    only_a, sam, sign_in_as,
};
use crate::storage::{BUSY_TIMEOUT, now};

const DAY: i64 = 24 * 3600;

fn all(storage: &Storage) -> Vec<String> {
    storage.everything_stored(None)
}

fn user(name: &str) -> UserName {
    UserName::parse(name).unwrap()
}

fn not_signed_in<T>(answer: Result<T, Denied>) -> bool {
    matches!(answer, Err(Denied::NotSignedIn))
}

/// The day on which each session was made, and that of its last use.
fn days(storage: &Storage) -> Vec<(i64, i64)> {
    let connection = storage.hold_database();
    let mut statement = connection
        .prepare("SELECT created_on, last_used_on FROM session ORDER BY rowid")
        .unwrap();
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)));
    rows.unwrap().map(Result::unwrap).collect()
}

#[test]
fn everyone_signs_in_to_their_own_household() {
    let (_folder, storage) = a_and_b();

    // In B someone has the same identifier as Sam.
    for (name, household, member) in [("sam", A, SAM), ("twin", B, SAM), ("ada", A, ADA)] {
        let (given, token) = storage.sign_in(&sign_in_as(name, name), now()).unwrap();

        assert_eq!((given.household, given.member), (id(household), id(member)));
        assert_eq!(given.lock, lock_of(name, "password"));
        let caller = storage.caller_of(&token, now()).unwrap().unwrap();
        assert_eq!(
            (caller.household, caller.member),
            (id(household), id(member))
        );
        storage.everything(&caller).unwrap();
    }
    // The sessions that were there go on.
    storage.everything(&sam().caller()).unwrap();
}

#[test]
fn nobody_signs_in_with_another_password() {
    let (_folder, storage) = a_and_b();
    let before = all(&storage);

    for (name, knows) in [
        ("ada", "sam"),
        ("ada", "nobody"),
        ("nobody", "ada"),
        ("kim", "kim"),
    ] {
        let answer = storage.sign_in(&sign_in_as(name, knows), now());

        assert!(
            matches!(answer, Err(Denied::WrongNameOrPassword)),
            "{name}: {answer:?}"
        );
    }
    assert!(all(&storage) == before);
}

#[test]
fn an_unknown_name_gets_the_same_work_each_time() {
    let (folder, storage) = only_a();
    let work = |storage: &Storage, name| storage.work_for(&user(name)).unwrap();

    let first = work(&storage, "nobody");
    assert_eq!(
        (first.memory_kib, first.passes),
        (WORK.memory_kib, WORK.passes)
    );
    assert_eq!(work(&storage, "nobody"), first);
    assert_ne!(work(&storage, "nobody2"), first);
    // Someone has this name.
    assert_eq!(work(&storage, "sam"), WORK);
    // The next start changes nothing.
    drop(storage);
    let storage = Storage::open(folder.path()).unwrap();
    assert_eq!(work(&storage, "nobody"), first);
    // Another server gives another salt, so nobody can work it out elsewhere.
    let elsewhere = tempfile::tempdir().unwrap();
    let other = Storage::open(elsewhere.path()).unwrap();
    assert_ne!(work(&other, "nobody"), first);
}

/// The table holds a message: when its form changes, an upgrade has to write the rows
/// again.
#[test]
fn stored_work_keeps_its_form() {
    let (_folder, storage) = only_a();
    let salt = "09".repeat(16);
    let write = format!("UPDATE password SET work = x'018080100c{salt}'");
    storage.hold_database().execute_batch(&write).unwrap();

    let expected = Work {
        memory_kib: 262_144,
        passes: 12,
        salt: [9; 16],
    };
    assert_eq!(storage.work_for(&user("ada")).unwrap(), expected);
}

/// All that a caller can ask of the database, with what would be accepted.
fn everything_asked(storage: &Storage, by: &Device, caller: &Caller) -> Vec<Result<(), Denied>> {
    let look = by.looks(storage);
    let lock = lock_of("new", "password");
    vec![
        storage.everything(caller).map(drop),
        storage.change(caller, &look.role(SAM, Role::Manager), now()),
        // What is there already.
        storage.write_record(caller, &look.everything.records[0]),
        storage.write_record(caller, &look.away(KIM, true)),
        storage.mend(caller, &crate::devices::mended()),
        storage.replace_password_lock(caller, &PasswordLock { lock }),
        storage.end_session(caller),
    ]
}

#[test]
fn an_ended_session_is_refused_at_once() {
    let (_folder, storage) = only_a();
    let (_, token) = storage.sign_in(&sign_in_as("ada", "ada"), now()).unwrap();
    let caller = storage.caller_of(&token, now()).unwrap().unwrap();
    storage.everything(&caller).unwrap();

    storage.end_session(&caller).unwrap();

    assert!(storage.caller_of(&token, now()).unwrap().is_none());
    let before = all(&storage);
    // Known before it ended, as when a body is still on its way.
    for (number, answer) in everything_asked(&storage, &ada(), &caller)
        .into_iter()
        .enumerate()
    {
        assert!(not_signed_in(answer), "{number}");
    }
    assert!(all(&storage) == before);
    // Her other session goes on, and can do all of this.
    for (number, answer) in everything_asked(&storage, &ada(), &ada().caller())
        .into_iter()
        .enumerate()
    {
        answer.unwrap_or_else(|denied| panic!("{number}: {denied:?}"));
    }
}

#[test]
fn a_session_is_worth_nothing_for_another_member() {
    let (_folder, storage) = a_and_b();
    let before = all(&storage);

    for (household, member) in [(A, ADA), (B, SAM), (A, KIM), (A, NEW)] {
        let caller = Caller {
            household: id(household),
            member: id(member),
            ..sam().caller()
        };
        assert!(not_signed_in(storage.everything(&caller)), "{member:x}");
        assert!(not_signed_in(storage.end_session(&caller)), "{member:x}");
        let lock = lock_of("new", "password");
        let replaced = storage.replace_password_lock(&caller, &PasswordLock { lock });
        assert!(not_signed_in(replaced), "{member:x}");
    }
    assert!(all(&storage) == before);
}

#[test]
fn a_session_ends_after_90_days_without_use() {
    let (_folder, storage) = only_a();
    let first = now();
    let known = |at: i64| storage.caller_of(&sam().token(), at).unwrap().is_some();
    let count = || days(&storage).len();

    // Used, so that it lasts from that day on.
    assert!(known(first + 89 * DAY));
    storage.clear_the_past(first + 89 * DAY);
    assert_eq!(count(), 2);

    // Ada's was not.
    storage.clear_the_past(first + 90 * DAY);
    assert_eq!(count(), 1);

    let last = first + (89 + 90) * DAY;
    storage.clear_the_past(last - DAY);
    // Not accepted either before it is deleted.
    assert!(!known(last));
    assert_eq!(count(), 1);
    storage.clear_the_past(last);
    assert_eq!(count(), 0);
}

#[test]
fn only_the_day_of_use_is_kept() {
    let (_folder, storage) = only_a();
    // Noon, so that an hour more is the same day.
    let noon = |days: i64| (now() / DAY + days) * DAY + DAY / 2;
    let uses = |at| storage.caller_of(&ada().token(), at).unwrap().unwrap();
    uses(noon(0));
    let made = sessions::day(noon(0));

    let caller = uses(noon(3));

    assert!(caller.first_use_today);
    assert_eq!(days(&storage)[0], (made, made + 3));
    // Nothing is written for the next one of that day.
    let changes = || storage.hold_database().total_changes();
    let before = changes();
    assert!(!uses(noon(3) + 3600).first_use_today);
    assert_eq!(changes(), before);
    // Not even whether two devices are used together.
    assert_eq!(days(&storage)[1].1, made);
    // The clock is behind for a while: the day never goes back.
    assert!(!uses(noon(1)).first_use_today);
    assert_eq!(days(&storage)[0], (made, made + 3));
}

/// A machine without a battery may start in 1970, until it hears the time.
#[test]
fn a_clock_that_was_behind_signs_nobody_out() {
    for behind in [1, 89, 90, 91, 20_000] {
        let (_folder, storage) = only_a();
        let today = now();
        let before = days(&storage);
        let known = |at: i64| storage.caller_of(&ada().token(), at).unwrap();

        let caller = known(today - behind * DAY).unwrap();
        storage.clear_the_past(today - behind * DAY);

        assert!(!caller.first_use_today, "{behind}");
        assert_eq!(days(&storage), before, "{behind}");
        storage.clear_the_past(today);
        assert!(known(today).is_some(), "{behind}");
    }
}

#[test]
fn a_use_that_cannot_be_written_now_is_written_next_time() {
    let (folder, storage) = only_a();
    let tomorrow = now() + DAY;
    let uses = || {
        storage
            .caller_of(&ada().token(), tomorrow)
            .unwrap()
            .unwrap()
    };
    let database = folder.path().join(crate::storage::DATABASE);
    let other = Connection::open(database).unwrap();
    other.execute_batch("BEGIN IMMEDIATE").unwrap();
    let start = Instant::now();

    let caller = uses();

    assert!(!caller.first_use_today);
    // SQLite would wait for 5 seconds.
    assert!(start.elapsed() < BUSY_TIMEOUT / 2);
    storage.everything(&caller).unwrap();
    other.execute_batch("COMMIT").unwrap();
    let timeout: i64 = storage
        .hold_database()
        .query_row("PRAGMA busy_timeout", [], |row| row.get(0))
        .unwrap();
    assert_eq!(u128::try_from(timeout).unwrap(), BUSY_TIMEOUT.as_millis());
    assert!(uses().first_use_today);
}

#[test]
fn a_database_that_fails_is_not_a_missing_session() {
    let (_folder, storage) = only_a();
    storage.break_sessions();
    let caller = ada().caller();

    assert!(matches!(
        storage.caller_of(&ada().token(), now()),
        Err(Denied::Failed(_))
    ));
    assert!(matches!(
        storage.everything(&caller),
        Err(Denied::Failed(_))
    ));
    assert!(matches!(
        storage.end_session(&caller),
        Err(Denied::Failed(_))
    ));
}

#[test]
fn a_lock_of_other_keys_is_not_taken() {
    let (_folder, storage) = a_and_b();
    let locks = || {
        ["ada", "sam", "bo", "cleo", "twin"].map(|name| {
            storage
                .sign_in(&sign_in_as(name, name), now())
                .unwrap()
                .0
                .lock
        })
    };
    let replace = |lock| storage.replace_password_lock(&ada().caller(), &PasswordLock { lock });
    let before = locks();

    // All that the server can tell is that these are no locks of a member's keys.
    for length in [0, 172, 174, 1169] {
        let answer = replace(vec![1; length]);
        assert!(
            matches!(answer, Err(Denied::Broken)),
            "{length}: {answer:?}"
        );
    }
    let mut of_another_format = lock_of("new", "password");
    of_another_format[0] = 9;
    assert!(matches!(replace(of_another_format), Err(Denied::Broken)));
    assert_eq!(locks(), before);

    let new = lock_of("new", "password");
    replace(new.clone()).unwrap();
    // Sent again by a device that did not get the answer.
    replace(new.clone()).unwrap();

    let mut expected = before;
    expected[0] = new;
    assert_eq!(locks(), expected);
    // The way in stays, and so does the recovery code.
    assert_eq!(storage.work_for(&user("ada")).unwrap(), WORK);
    let stored = all(&storage).concat();
    let recovery = lock_of("ada", "recovery");
    let recovery: String = recovery.iter().map(|byte| format!("{byte:02X}")).collect();
    assert!(stored.contains(&recovery));
}

#[test]
fn a_session_that_ended_is_in_no_file() {
    let (folder, storage) = only_a();
    let device = device_of("sam");
    let wanted = [device.as_str().as_bytes(), &sam().token().fingerprint()];
    for wanted in wanted {
        assert!(!files_with(folder.path(), &[wanted]).is_empty());
    }

    storage.end_session(&sam().caller()).unwrap();

    assert_eq!(files_with(folder.path(), &wanted), Vec::<String>::new());
}

fn message() -> SetUp {
    devices::DRAFT.message(devices::SETUP_CODE, &device_of("ada"))
}

#[test]
fn a_household_is_set_up_as_a_whole() {
    let (_folder, storage) = devices::empty();
    assert!(!storage.has_account().unwrap());
    let sent = message();

    let token = storage.set_up(&sent, now()).unwrap();

    assert!(storage.has_account().unwrap());
    let founding = sent.founding.entry.read().unwrap();
    let caller = storage.caller_of(&token, now()).unwrap().unwrap();
    assert_eq!(
        (caller.household, caller.member),
        (founding.household, founding.by)
    );
    let given = storage.everything(&caller).unwrap();
    assert_eq!(given.entries, std::slice::from_ref(&sent.founding.entry));
    assert_eq!(given.locks.len(), 1);
    let sealed = |record: &SealedRecord| given.records.contains(record);
    assert!(sealed(&sent.settings) && sealed(&sent.profile));
    assert_eq!(given.records.len(), 2);
    // Signing in gives the same.
    assert_eq!(storage.work_for(&sent.user_name).unwrap(), sent.work);
    let sign_in = SignIn {
        user_name: user("ada"),
        proof: message().proof,
        device: device_of("ada"),
    };
    let (signed_in, _) = storage.sign_in(&sign_in, now()).unwrap();
    assert_eq!(signed_in.lock, sent.password_lock);
    assert_eq!(
        (signed_in.household, signed_in.member),
        (caller.household, caller.member)
    );
}

#[test]
fn a_server_is_set_up_once() {
    let (_folder, storage) = only_a();
    let before = all(&storage);

    let answer = storage.set_up(&message(), now());

    assert!(matches!(answer, Err(Denied::AlreadySetUp)), "{answer:?}");
    assert!(all(&storage) == before);
}

/// A set-up sent again opens a session. Another member of the household knows its
/// founding too, but did not send it.
#[test]
fn only_the_founder_sends_a_set_up_again() {
    let (_folder, storage) = only_a();
    let founding = storage
        .everything(&ada().caller())
        .unwrap()
        .entries
        .remove(0);
    let sends = |name: &str, founding: &SignedEntry| {
        let mut sent = message();
        let SignIn {
            user_name, proof, ..
        } = sign_in_as(name, name);
        (sent.user_name, sent.proof) = (user_name, proof);
        sent.founding.entry = founding.clone();
        storage.set_up(&sent, now())
    };

    let again = sends("ada", &founding).unwrap();
    storage.caller_of(&again, now()).unwrap().unwrap();

    // Made anew by the founder, it is not the one that is stored.
    let anew = Submitted::found(id(A), id(ADA), ada().secret, &mut devices::rng());
    let anew = anew.unwrap().2.entry;
    for (name, founding) in [("sam", &founding), ("nobody", &founding), ("ada", &anew)] {
        let answer = sends(name, founding);
        assert!(
            matches!(answer, Err(Denied::AlreadySetUp)),
            "{name}: {answer:?}"
        );
    }
}

#[test]
fn nothing_of_a_broken_set_up_is_stored() {
    let (_folder, storage) = devices::empty();
    let mut wrong = [message(), message(), message()];
    wrong[0].recovery_lock.pop();
    // Not in its settled form: nobody could sign in with it.
    wrong[1].user_name = user("ad\u{e1}".replace('\u{e1}', "a\u{301}").as_str());
    wrong[2].work.passes = 1;
    for (number, sent) in wrong.iter().enumerate() {
        let answer = storage.set_up(sent, now());
        assert!(
            matches!(answer, Err(Denied::Broken)),
            "{number}: {answer:?}"
        );
    }
    // The last thing that is written.
    let refuse = "CREATE TRIGGER refuse BEFORE INSERT ON session
                  BEGIN SELECT RAISE(ABORT, 'no'); END";
    storage.hold_database().execute_batch(refuse).unwrap();
    assert!(matches!(
        storage.set_up(&message(), now()),
        Err(Denied::Failed(_))
    ));

    assert_eq!(all(&storage), Vec::<String>::new());
    assert!(!storage.has_account().unwrap());
    storage
        .hold_database()
        .execute_batch("DROP TRIGGER refuse")
        .unwrap();
    storage.set_up(&message(), now()).unwrap();
}
