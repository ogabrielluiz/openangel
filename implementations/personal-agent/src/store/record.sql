-- What a restore of the store must not undo (rule 15).
-- A change to this file needs a new version for RECORD in format.rs.

-- One row. `start` is a new name at each start of the agent. `change` rises with each change to
-- the record.
CREATE TABLE about (
    start TEXT NOT NULL,
    change INTEGER NOT NULL
);

-- How far each earlier start came. A store names the last change it has and the start that made
-- it, so a store with a change that this record never had is noticed.
CREATE TABLE earlier_starts (
    start TEXT PRIMARY KEY NOT NULL,
    change INTEGER NOT NULL
);

-- `change` is the number of the last change to the row. While the answer is set aside, `aside_first`
-- and `aside_at` are the number and the time of the change that did it. The person can do it again to
-- take away a text that waits, and `aside_last` is the number of the last time. A new version clears
-- all three.
CREATE TABLE permissions (
    id TEXT PRIMARY KEY NOT NULL,
    change INTEGER NOT NULL,
    client_id TEXT NOT NULL,
    refused TEXT NOT NULL,
    highest_version INTEGER NOT NULL,
    aside_at INTEGER,
    aside_first INTEGER CHECK ((aside_first IS NULL) = (aside_at IS NULL)),
    aside_last INTEGER CHECK ((aside_last IS NULL) = (aside_at IS NULL)),
    ended_at INTEGER
);

-- Each request that the person decided on. After a no there is no permission.
CREATE TABLE decisions (
    request_id TEXT PRIMARY KEY NOT NULL,
    permission_id TEXT UNIQUE REFERENCES permissions(id)
);
