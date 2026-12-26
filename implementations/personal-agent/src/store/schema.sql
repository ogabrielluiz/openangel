-- A change to this file needs a new STORE_VERSION in format.rs.

-- One row. The last change to the record that this store has, and the start of the agent that made
-- it.
CREATE TABLE known_record (
    start TEXT NOT NULL,
    change INTEGER NOT NULL
);

CREATE TABLE sessions (
    id_hash BLOB PRIMARY KEY NOT NULL,
    expires_at INTEGER NOT NULL,
    csrf TEXT NOT NULL
);

CREATE TABLE clients (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    secret_hash BLOB NOT NULL,
    return_address TEXT NOT NULL
);

CREATE TABLE notes (
    number INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT UNIQUE NOT NULL,
    text TEXT NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE TABLE requests (
    id TEXT PRIMARY KEY NOT NULL,
    client_id TEXT NOT NULL REFERENCES clients(id),
    question TEXT NOT NULL,
    purpose TEXT NOT NULL,
    account TEXT NOT NULL,
    lasts_seconds INTEGER NOT NULL,
    stop_within_seconds INTEGER NOT NULL,
    decide_by INTEGER NOT NULL
);

CREATE TABLE drafts (
    request_id TEXT PRIMARY KEY NOT NULL REFERENCES requests(id) ON DELETE CASCADE,
    draft TEXT NOT NULL
);

CREATE TABLE permissions (
    id TEXT PRIMARY KEY NOT NULL,
    request_id TEXT NOT NULL UNIQUE REFERENCES requests(id),
    approved_form TEXT,
    approved_in BLOB,
    highest_sent INTEGER NOT NULL DEFAULT 0,
    connection INTEGER,
    ask_by INTEGER,
    sends_unseen INTEGER NOT NULL
        CHECK (sends_unseen IN (0, 1) AND (sends_unseen = 0 OR ask_by IS NULL)),
    expiry_recorded INTEGER,
    revoked_at INTEGER,
    replaced_by TEXT CHECK (replaced_by IS NULL OR revoked_at IS NOT NULL),
    current_version INTEGER,
    compared_notes TEXT NOT NULL DEFAULT '[]',
    refused TEXT NOT NULL DEFAULT '{}',
    revision INTEGER NOT NULL DEFAULT 0,
    aside_before_receipt INTEGER NOT NULL DEFAULT 0,
    empty_reply_notes TEXT,
    FOREIGN KEY (id, current_version) REFERENCES answer_versions(permission_id, version)
        DEFERRABLE INITIALLY DEFERRED
);

CREATE VIEW open_requests AS
SELECT r.* FROM requests r WHERE NOT EXISTS (
    SELECT 1 FROM permissions p WHERE p.request_id = r.id
);

CREATE INDEX permissions_due ON permissions(ask_by)
    WHERE revoked_at IS NULL AND expiry_recorded IS NULL;

CREATE TABLE answer_versions (
    permission_id TEXT NOT NULL REFERENCES permissions(id) ON DELETE CASCADE,
    version INTEGER NOT NULL CHECK (version >= 1),
    text TEXT NOT NULL,
    effective_at INTEGER NOT NULL,
    author TEXT NOT NULL CHECK (author IN ('person', 'personalAgent')),
    typed INTEGER NOT NULL CHECK (typed IN (0, 1) AND (typed = 0 OR author = 'person')),
    cited TEXT NOT NULL,
    PRIMARY KEY (permission_id, version)
);

CREATE TABLE removed_sentences (
    permission_id TEXT NOT NULL REFERENCES permissions(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    text TEXT NOT NULL,
    notes TEXT NOT NULL,
    PRIMARY KEY (permission_id, position)
);

CREATE TABLE tokens (
    token_hash BLOB PRIMARY KEY NOT NULL,
    client_id TEXT NOT NULL REFERENCES clients(id),
    expires_at INTEGER NOT NULL
);

CREATE INDEX tokens_due ON tokens(expires_at);

CREATE TABLE history (
    row_number INTEGER PRIMARY KEY,
    event TEXT NOT NULL
);

CREATE INDEX history_permission_kind ON history(
    json_extract(event, '$.permission'), json_extract(event, '$.kind')
) WHERE json_valid(event);

CREATE TABLE held_texts (
    permission_id TEXT PRIMARY KEY NOT NULL REFERENCES permissions(id) ON DELETE CASCADE,
    id TEXT UNIQUE NOT NULL,
    revision INTEGER NOT NULL,
    draft TEXT NOT NULL,
    reason TEXT NOT NULL
);
