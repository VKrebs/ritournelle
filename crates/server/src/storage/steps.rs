//! The tables of the database, and how they came to be.

/// How the data got its present form, oldest first. A released step is never
/// edited: new ones are added after it.
pub const STEPS: &[&str] = &[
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
    // All that lets someone in goes with their account.
    "CREATE TABLE password (
        account_id BLOB PRIMARY KEY REFERENCES account (id) ON DELETE CASCADE,
        -- As the message `Work` is sent, with its format number.
        work BLOB NOT NULL,
        -- Made from what the device sends to prove the password.
        check_value BLOB NOT NULL CHECK (length(check_value) = 32),
        -- The member's keys, which only the password opens.
        lock BLOB NOT NULL CHECK (length(lock) = 173)
    ) STRICT;
    CREATE TABLE recovery (
        account_id BLOB PRIMARY KEY REFERENCES account (id) ON DELETE CASCADE,
        -- The same keys, which only the recovery code opens.
        lock BLOB NOT NULL CHECK (length(lock) = 173)
    ) STRICT;
    CREATE TABLE session (
        -- Of the token, which only the device has.
        token_hash BLOB PRIMARY KEY CHECK (length(token_hash) = 32),
        account_id BLOB NOT NULL REFERENCES account (id) ON DELETE CASCADE,
        device TEXT NOT NULL,
        -- Days since 1970: nobody needs to know at what time someone was here.
        created_on INTEGER NOT NULL,
        last_used_on INTEGER NOT NULL
    ) STRICT;
    CREATE INDEX session_of_account ON session (account_id);
    -- The server fills it when it starts, with random bytes of the operating system.
    ALTER TABLE server ADD COLUMN secret BLOB CHECK (length(secret) = 32);",
];
