use chrono::TimeDelta;
use subtle::ConstantTimeEq;

use super::{
    rows::{Millis, stored},
    *,
};

pub(crate) const SESSION_LIFETIME: TimeDelta = TimeDelta::hours(12);

pub(crate) fn clear_sessions(connection: &Connection) -> rusqlite::Result<()> {
    connection.execute("DELETE FROM sessions", [])?;
    Ok(())
}

pub(crate) struct Session {
    id: String,
    csrf: String,
}

#[derive(Clone)]
pub(crate) struct Change(());

impl crate::data_dir::OwnerToken {
    fn authorize(&self, token: &str) -> Option<Change> {
        bool::from(digest(&self.0).ct_eq(&digest(token))).then_some(Change(()))
    }
}

impl crate::data_dir::SignInCode {
    fn verify(&self, code: &str) -> bool {
        bool::from(digest(&self.0).ct_eq(&digest(code)))
    }
}

impl Store {
    pub(crate) fn authorize_owner(&self, token: &str) -> Option<Change> {
        self.0.owner_token().authorize(token)
    }

    pub(crate) fn sign_in(&self, code: &str) -> Result<Option<Session>> {
        if !self.0.sign_in_code().verify(code) {
            return Ok(None);
        }
        let session = Session {
            id: self.0.ids.opaque(),
            csrf: self.0.ids.opaque(),
        };
        self.0.write(|tx, now| {
            tx.execute("DELETE FROM sessions WHERE expires_at <= ?1", [Millis(now)])?;
            tx.execute(
                "INSERT INTO sessions (id_hash, expires_at, csrf) VALUES (?1, ?2, ?3)",
                params![
                    session.digest(),
                    Millis(now + SESSION_LIFETIME),
                    session.csrf
                ],
            )?;
            Ok(Some(session))
        })
    }

    pub(crate) fn session(&self, id: &str) -> Result<Option<Session>> {
        self.0.read(|conn, now| {
            Ok(conn
                .query_row(
                    "SELECT csrf FROM sessions WHERE id_hash = ?1 AND expires_at > ?2",
                    params![digest(id), Millis(now)],
                    |row| {
                        Ok(Session {
                            id: id.to_owned(),
                            csrf: stored(row, "csrf")?,
                        })
                    },
                )
                .optional()?)
        })
    }

    pub(crate) fn sign_out(&self, _: &Change, session: &Session) -> Result<()> {
        self.0.write(|tx, _| {
            tx.execute(
                "DELETE FROM sessions WHERE id_hash = ?1",
                [session.digest()],
            )?;
            Ok(())
        })
    }
}

impl Session {
    pub(crate) fn id(&self) -> &str {
        &self.id
    }

    /// How the store names this session.
    pub(super) fn digest(&self) -> [u8; 32] {
        digest(&self.id)
    }

    pub(crate) fn csrf(&self) -> &str {
        &self.csrf
    }

    pub(crate) fn confirm(&self, value: &str) -> Option<Change> {
        bool::from(digest(&self.csrf).ct_eq(&digest(value))).then_some(Change(()))
    }
}
