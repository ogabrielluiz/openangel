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

CREATE TABLE trial_clock (retired_through INTEGER NOT NULL);
INSERT INTO trial_clock VALUES (0);

CREATE TRIGGER retire_reply AFTER DELETE ON trial_replies
BEGIN
    UPDATE trial_clock SET retired_through = max(retired_through, OLD.expires_at);
END;
