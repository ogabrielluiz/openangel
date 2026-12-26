use rusqlite::{
    ToSql, Transaction,
    types::{FromSql, FromSqlError, FromSqlResult, ToSqlOutput, Value, ValueRef},
};
use serde::{Deserialize, Serialize};

use super::{rows::stored, *};

macro_rules! events {
    ($($kind:ident => $name:literal $({ $($(#[$field_attr:meta])* $field:ident: $value:ty),* $(,)? })?),* $(,)?) => {
        #[derive(Deserialize, Serialize)]
        #[serde(tag = "kind", rename_all_fields = "camelCase")]
        pub(crate) enum Event {
            $(#[serde(rename = $name)] $kind $({ $($(#[$field_attr])* $field: $value),* })?),*
        }

        #[allow(dead_code)] // The fixture covers kinds without a per-kind query.
        enum EventKind { $($kind),* }

        impl EventKind {
            fn as_str(&self) -> &'static str {
                match self { $(Self::$kind => $name),* }
            }
        }

        #[cfg(test)]
        const EVENT_KINDS: &[EventKind] = &[$(EventKind::$kind),*];
    };
}

events! {
    Requested => "requested" {
        #[serde(flatten)]
        details: RequestDetails,
        decide_by: Timestamp,
    },
    Shared => "shared" {
        mode: Sharing,
    },
    NotShared => "notShared",
    DecisionLost => "decisionLost",
    RequestExpired => "requestExpired",
    RequestReplaced => "requestReplaced" { by: RequestId },
    Read => "read" {
        version: Option<VersionNumber>,
        received: Option<VersionNumber>,
        highest_received: VersionNumber,
    },
    Version => "version" {
        version: VersionNumber,
        text: AnswerText,
        author: Author,
    },
    SetAside => "setAside",
    Held => "held" {
        id: String,
        text: AnswerText,
        reason: HoldReason,
    },
    HeldSent => "heldSent" { id: String, version: VersionNumber },
    HeldDropped => "heldDropped" { id: String },
    HeldDiscarded => "heldDiscarded" { id: String },
    Revoked => "revoked",
    Replaced => "replaced" { by: PermissionId },
    Expired => "expired",
    UnreadRemoved => "unreadRemoved",
}

impl From<Revocation> for Event {
    fn from(revocation: Revocation) -> Self {
        revocation
            .replaced_by
            .map_or(Self::Revoked, |by| Self::Replaced { by })
    }
}

pub(super) struct Subject<'a> {
    pub(super) client: &'a ClientId,
    pub(super) request: &'a RequestId,
    pub(super) permission: Option<&'a PermissionId>,
}

impl<'a> From<&'a Permission> for Subject<'a> {
    fn from(permission: &'a Permission) -> Self {
        permission.request.subject(Some(&permission.id))
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct HistoryRecord<T> {
    at: Timestamp,
    client_id: ClientId,
    permission: Option<PermissionId>,
    request: RequestId,
    #[serde(flatten)]
    event: T,
}

impl<T: Serialize> ToSql for HistoryRecord<T> {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        serde_json::to_string(self)
            .map(|json| ToSqlOutput::Owned(Value::Text(json)))
            .map_err(|error| rusqlite::Error::ToSqlConversionFailure(error.into()))
    }
}

impl FromSql for HistoryRecord<Event> {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        serde_json::from_str(value.as_str()?).map_err(|error| FromSqlError::Other(error.into()))
    }
}

pub(crate) struct HistoryEntry {
    pub(crate) row: i64,
    pub(crate) at: Timestamp,
    pub(crate) client_id: ClientId,
    pub(crate) client_name: Line,
    pub(crate) permission: Option<PermissionId>,
    pub(crate) request: RequestId,
    pub(crate) event: Event,
}

pub(crate) struct HistoryPage {
    pub(crate) entries: Vec<HistoryEntry>,
    pub(crate) after: Option<i64>,
}

pub(super) fn record(
    tx: &Transaction<'_>,
    subject: Subject<'_>,
    at: Timestamp,
    event: &Event,
) -> rusqlite::Result<()> {
    let record = HistoryRecord {
        at,
        client_id: subject.client.clone(),
        permission: subject.permission.cloned(),
        request: subject.request.clone(),
        event,
    };
    tx.execute("INSERT INTO history (event) VALUES (?1)", [record])?;
    Ok(())
}

pub(super) fn page(conn: &Connection, after: i64, limit: u32) -> Result<HistoryPage> {
    let mut statement = conn.prepare(
        "SELECT h.row_number, h.event, c.name AS client_name FROM history h
         JOIN clients c ON c.id = json_extract(h.event, '$.clientId')
         WHERE h.row_number > ?1 ORDER BY h.row_number LIMIT ?2",
    )?;
    let mut entries = statement
        .query_map(params![after, i64::from(limit) + 1], |row| {
            let record: HistoryRecord<Event> = stored(row, "event")?;
            Ok(HistoryEntry {
                row: stored(row, "row_number")?,
                at: record.at,
                client_id: record.client_id,
                client_name: stored(row, "client_name")?,
                permission: record.permission,
                request: record.request,
                event: record.event,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let after = if entries.len() > limit as usize {
        entries.pop();
        entries.last().map(|entry| entry.row)
    } else {
        None
    };
    Ok(HistoryPage { entries, after })
}

fn events_of<T>(
    conn: &Connection,
    id: &PermissionId,
    kind: EventKind,
    limit: u32,
    select: impl Fn(HistoryRecord<Event>) -> Option<T>,
) -> rusqlite::Result<Vec<T>> {
    conn.prepare(
        "SELECT event FROM history
         WHERE json_valid(event) AND json_extract(event, '$.permission') = ?1
         AND json_extract(event, '$.kind') = ?2 ORDER BY row_number DESC LIMIT ?3",
    )?
    .query_map(params![id, kind.as_str(), limit], |row| {
        let record = stored(row, "event")?;
        select(record).ok_or_else(|| {
            rusqlite::Error::FromSqlConversionFailure(
                0,
                rusqlite::types::Type::Text,
                "unexpected history event".into(),
            )
        })
    })?
    .collect()
}

pub(super) fn recent_reads(
    conn: &Connection,
    id: &PermissionId,
) -> rusqlite::Result<Vec<ReadRecord>> {
    events_of(conn, id, EventKind::Read, 3, |record| match record.event {
        Event::Read { version, .. } => Some(ReadRecord {
            at: record.at,
            version,
        }),
        _ => None,
    })
}

fn last_at(
    conn: &Connection,
    id: &PermissionId,
    kind: EventKind,
) -> rusqlite::Result<Option<Timestamp>> {
    Ok(events_of(conn, id, kind, 1, |record| Some(record.at))?
        .into_iter()
        .next())
}

/// Whether the history says that the permission is over.
pub(super) fn says_ended(conn: &Connection, id: &PermissionId) -> rusqlite::Result<bool> {
    for end in [
        EventKind::Revoked,
        EventKind::Replaced,
        EventKind::Expired,
        EventKind::UnreadRemoved,
    ] {
        if last_at(conn, id, end)?.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn set_aside_at(
    conn: &Connection,
    id: &PermissionId,
) -> rusqlite::Result<Option<Timestamp>> {
    last_at(conn, id, EventKind::SetAside)
}

pub(super) fn last_asked_at(
    conn: &Connection,
    id: &PermissionId,
) -> rusqlite::Result<Option<Timestamp>> {
    last_at(conn, id, EventKind::Held)
}

/// The version that a waiting text became when the person sent it.
pub(super) fn sent_version(
    conn: &Connection,
    id: &PermissionId,
    held: &str,
) -> rusqlite::Result<Option<VersionNumber>> {
    let sent = events_of(
        conn,
        id,
        EventKind::HeldSent,
        u32::MAX,
        |record| match record.event {
            Event::HeldSent { id, version } => Some((id, version)),
            _ => None,
        },
    )?;
    let sent = sent.into_iter().find(|(id, _)| id == held);
    Ok(sent.map(|(_, version)| version))
}

#[cfg(test)]
mod tests;
