CREATE TABLE trial_replies (
    client_id TEXT NOT NULL REFERENCES clients(id),
    key_hash BLOB NOT NULL,
    terms_hash BLOB NOT NULL,
    request_id TEXT NOT NULL,
    decide_by INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    PRIMARY KEY (client_id, key_hash)
);

CREATE INDEX trial_replies_due ON trial_replies(expires_at);
