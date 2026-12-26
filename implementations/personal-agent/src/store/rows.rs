use rusqlite::{Connection, OptionalExtension, Row};

use super::*;

use rusqlite::{
    ToSql,
    types::{FromSql, FromSqlError, FromSqlResult, ToSqlOutput, ValueRef},
};

pub(super) fn stored<T: FromSql>(row: &Row<'_>, column: &str) -> rusqlite::Result<T> {
    let index = row.as_ref().column_index(column)?;
    let value = row.get_ref(index)?;
    T::column_result(value).map_err(|cause| {
        let target = std::any::type_name::<T>();
        rusqlite::Error::FromSqlConversionFailure(
            index,
            value.data_type(),
            format!("cannot read column {column} as {target}: {cause}").into(),
        )
    })
}

/// A column that holds a value as JSON. An empty one is `null`.
pub(super) fn json<T: serde::de::DeserializeOwned>(
    row: &Row<'_>,
    column: &str,
) -> rusqlite::Result<T> {
    let raw: Option<String> = stored(row, column)?;
    serde_json::from_str(raw.as_deref().unwrap_or("null")).map_err(|error| {
        let index = row.as_ref().column_index(column).unwrap_or_default();
        rusqlite::Error::FromSqlConversionFailure(index, rusqlite::types::Type::Text, error.into())
    })
}

pub(super) struct Millis(pub(super) Timestamp);

impl FromSql for Millis {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        Timestamp::from_timestamp_millis(i64::column_result(value)?)
            .map(Self)
            .ok_or_else(|| FromSqlError::Other("invalid timestamp".into()))
    }
}

impl ToSql for Millis {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(self.0.timestamp_millis().into())
    }
}

pub(super) fn load_company(conn: &Connection, id: &ClientId) -> rusqlite::Result<Option<Company>> {
    conn.query_row("SELECT name FROM clients WHERE id = ?1", [id], |row| {
        Ok(Company {
            id: id.clone(),
            name: stored(row, "name")?,
        })
    })
    .optional()
}

const PERMISSION_FIELDS: &str =
    "SELECT r.*, p.id AS permission_id, c.name AS client_name, p.ask_by,
            p.sends_unseen, p.expiry_recorded, p.revoked_at, p.replaced_by,
            p.highest_sent, p.connection,
            (SELECT h.reason FROM held_texts h WHERE h.permission_id = p.id) AS waiting
       FROM permissions p JOIN requests r ON r.id = p.request_id
       JOIN clients c ON c.id = r.client_id";

pub(super) fn load_permission(
    conn: &Connection,
    id: &PermissionId,
) -> rusqlite::Result<Option<Permission>> {
    conn.query_row(
        &format!("{PERMISSION_FIELDS} WHERE p.id = ?1"),
        [id],
        permission,
    )
    .optional()
}

/// The active permission for the same question. A yes to this request replaces it.
pub(super) fn active_for(
    conn: &Connection,
    request: &Request,
    now: Timestamp,
) -> rusqlite::Result<Option<Permission>> {
    let topic = request.topic();
    Ok(list_permissions(conn)?.into_iter().find(|permission| {
        permission.status(now) == Status::Active && permission.request.topic() == topic
    }))
}

pub(super) fn company_permission(
    conn: &Connection,
    id: &PermissionId,
    client: &ClientId,
) -> rusqlite::Result<Option<Permission>> {
    conn.query_row(
        &format!("{PERMISSION_FIELDS} WHERE p.id = ?1 AND r.client_id = ?2"),
        params![id, client],
        permission,
    )
    .optional()
}

pub(super) fn list_permissions(conn: &Connection) -> rusqlite::Result<Vec<Permission>> {
    conn.prepare(&format!("{PERMISSION_FIELDS} ORDER BY p.rowid"))?
        .query_map([], permission)?
        .collect()
}

fn permission(row: &Row<'_>) -> rusqlite::Result<Permission> {
    Ok(Permission {
        id: stored(row, "permission_id")?,
        request: request_from_row(row)?,
        ask_by: stored::<Option<Millis>>(row, "ask_by")?.map(|at| at.0),
        sends_unseen: stored(row, "sends_unseen")?,
        waiting: stored(row, "waiting")?,
        expired_at: stored::<Option<Millis>>(row, "expiry_recorded")?.map(|at| at.0),
        revocation: revocation(row)?,
        connection: stored(row, "connection")?,
        highest_sent: stored(row, "highest_sent")?,
    })
}

pub(super) fn revocation(row: &Row<'_>) -> rusqlite::Result<Option<Revocation>> {
    let at: Option<Millis> = stored(row, "revoked_at")?;
    at.map(|at| {
        Ok(Revocation {
            at: at.0,
            replaced_by: stored(row, "replaced_by")?,
        })
    })
    .transpose()
}

pub(super) fn request_from_row(row: &Row<'_>) -> rusqlite::Result<Request> {
    Ok(Request {
        id: stored(row, "id")?,
        company: Company {
            id: stored(row, "client_id")?,
            name: stored(row, "client_name")?,
        },
        details: RequestDetails {
            question: stored(row, "question")?,
            purpose: stored(row, "purpose")?,
            account: stored(row, "account")?,
            terms: Terms {
                lasts: stored(row, "lasts_seconds")?,
                stop_within: stored(row, "stop_within_seconds")?,
            },
        },
        decide_by: stored::<Millis>(row, "decide_by")?.0,
    })
}

pub(super) fn load_answer(
    conn: &Connection,
    id: &PermissionId,
) -> rusqlite::Result<Option<(VersionNumber, AnswerText)>> {
    Ok(load_current(conn, id)?.map(|version| (version.version, version.text)))
}

pub(super) fn load_current(
    conn: &Connection,
    id: &PermissionId,
) -> rusqlite::Result<Option<Version>> {
    conn.query_row(
        "SELECT v.version, v.text, v.effective_at, v.author FROM permissions p JOIN answer_versions v
         ON v.permission_id = p.id AND v.version = p.current_version WHERE p.id = ?1",
        [id],
        version,
    )
    .optional()
}

pub(super) fn version(row: &Row<'_>) -> rusqlite::Result<Version> {
    Ok(Version {
        version: stored(row, "version")?,
        text: stored(row, "text")?,
        effective_at: stored::<Millis>(row, "effective_at")?.0,
        author: stored(row, "author")?,
    })
}
