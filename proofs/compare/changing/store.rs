//! What the store of the agent has.

use super::*;
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde_json::Value;

fn open_store(server: &Server) -> Connection {
    Connection::open_with_flags(server.store_path(), OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap()
}

/// The newest version of a permission.
pub(super) struct Newest {
    pub number: usize,
    pub author: String,
    pub text: String,
}

impl Play {
    /// The permission of this company that stands, for which the agent writes
    pub(super) fn standing(&self, company: usize) -> String {
        let store = open_store(&self.server);
        let query = "SELECT p.id FROM permissions p JOIN requests r ON r.id = p.request_id
                     WHERE r.client_id = ?1 AND p.ask_by IS NULL AND p.revoked_at IS NULL";
        let found = store.query_row(query, [COMPANIES[company].id], |row| row.get(0));
        found.expect("the agent writes for a question that has no permission which stands")
    }

    pub(super) fn version_of(&self, id: &str) -> Option<Newest> {
        let store = open_store(&self.server);
        let query = "SELECT version, author, text FROM answer_versions WHERE permission_id = ?1
                     ORDER BY version DESC LIMIT 1";
        store
            .query_row(query, [id], |row| {
                Ok(Newest {
                    number: row.get::<_, i64>(0)? as usize,
                    author: row.get(1)?,
                    text: row.get(2)?,
                })
            })
            .optional()
            .unwrap()
    }

    pub(super) fn last_row(&self) -> i64 {
        let store = open_store(&self.server);
        store
            .query_row(
                "SELECT IFNULL(MAX(row_number), 0) FROM history",
                [],
                |row| row.get(0),
            )
            .unwrap()
    }

    /// The first event of this kind that the history has for a permission after this row.
    pub(super) fn history_since(&self, row: i64, id: &str, kind: &str) -> Option<Value> {
        let store = open_store(&self.server);
        let query = "SELECT event FROM history WHERE row_number > ?1 AND json_extract(event, '$.permission') = ?2
                     AND json_extract(event, '$.kind') = ?3 ORDER BY row_number LIMIT 1";
        let event = store
            .query_row(query, (row, id, kind), |row| row.get::<_, String>(0))
            .optional()
            .unwrap();
        event.map(|event| serde_json::from_str(&event).unwrap())
    }
}
