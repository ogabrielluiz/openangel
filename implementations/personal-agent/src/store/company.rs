use chrono::TimeDelta;
use subtle::ConstantTimeEq;

use super::{
    answers::record_read_state,
    requests::insert_request,
    rows::{Millis, company_permission, load_answer, load_company, stored},
    *,
};

#[derive(Clone)]
pub(crate) struct CompanyStore(pub(super) Arc<Engine>);

#[derive(Clone)]
pub(crate) struct TokenStore(pub(super) Arc<Engine>);

#[derive(Debug)]
pub(crate) enum TokenFailure {
    InvalidRequest,
    UnsupportedFlow,
    InvalidClient,
    Internal,
}

impl From<rusqlite::Error> for TokenFailure {
    fn from(error: rusqlite::Error) -> Self {
        database_error(error);
        Self::Internal
    }
}

pub(crate) struct PermissionRead {
    pub(crate) permission: Permission,
    pub(crate) status: Status,
    pub(crate) answer: Option<ReadAnswer>,
}

impl CompanyStore {
    pub(crate) fn create_request(
        &self,
        client: ClientId,
        details: RequestDetails,
    ) -> Result<Request> {
        self.0
            .write(|tx, now| self.new_request(tx, now, &client, details))
    }

    pub(super) fn new_request(
        &self,
        tx: &rusqlite::Transaction<'_>,
        now: Timestamp,
        client: &ClientId,
        details: RequestDetails,
    ) -> Result<Request> {
        let open: i64 = tx.query_row(
            "SELECT COUNT(*) AS open_count FROM open_requests WHERE client_id = ?1",
            [client],
            |row| stored(row, "open_count"),
        )?;
        if open >= MAX_OPEN_REQUESTS {
            return Err(Failure::TooManyOpenRequests);
        }
        let request = Request {
            id: RequestId::generated(self.0.ids.opaque()),
            company: load_company(tx, client)?.ok_or(Failure::Internal)?,
            details,
            decide_by: now + DECISION_WINDOW,
        };
        insert_request(tx, &request, now)?;
        Ok(request)
    }

    pub(crate) fn authenticate(&self, token: &AccessToken) -> Result<ClientId> {
        self.0.read(|conn, now| authenticate(conn, token, now))
    }

    pub(crate) fn read(
        &self,
        client: &ClientId,
        id: &PermissionId,
        proof: ReadProof,
    ) -> Result<PermissionRead> {
        self.0.write(|tx, now| {
            let permission = company_permission(tx, id, client)?.ok_or(Failure::Denied)?;
            let received = authorize_read(&permission, proof)?;
            let status = permission.status(now);
            if status == Status::Active && permission.waiting == Some(HoldReason::NewestLost) {
                return Err(Failure::NewestLost);
            }
            let answer = if status == Status::Active {
                load_answer(tx, id)?.map(|(version, text)| ReadAnswer {
                    version,
                    text,
                    use_by: permission
                        .request
                        .details
                        .terms
                        .use_by(now, permission.ask_by),
                })
            } else {
                None
            };
            let version = answer.as_ref().map(|answer| answer.version);
            let previous = match permission.connection {
                ConnectionState::AwaitingFirstRead => VersionNumber::ZERO,
                ConnectionState::Connected { highest_received } => highest_received,
            };
            let highest_received = received
                .filter(|reported| *reported <= permission.highest_sent)
                .map_or(previous, |reported| previous.max(reported));
            let highest_sent = permission
                .highest_sent
                .max(version.unwrap_or(VersionNumber::ZERO));
            record_read_state(tx, id, highest_sent, highest_received)?;
            record(
                tx,
                (&permission).into(),
                now,
                &Event::Read {
                    version,
                    received,
                    highest_received,
                },
            )?;
            Ok(PermissionRead {
                permission,
                status,
                answer,
            })
        })
    }
}

fn authorize_read(permission: &Permission, proof: ReadProof) -> Result<Option<VersionNumber>> {
    match proof {
        ReadProof::Request(actual) if permission.request.id == actual => Ok(None),
        ReadProof::Received(version)
            if matches!(permission.connection, ConnectionState::Connected { .. }) =>
        {
            Ok(Some(version))
        }
        _ => Err(Failure::Denied),
    }
}

fn authenticate(conn: &Connection, token: &AccessToken, now: Timestamp) -> Result<ClientId> {
    conn.query_row(
        "SELECT client_id FROM tokens WHERE token_hash = ?1 AND expires_at > ?2",
        params![digest(&token.0), Millis(now)],
        |row| stored(row, "client_id"),
    )
    .optional()?
    .ok_or(Failure::Unauthorized)
}

impl TokenStore {
    pub(crate) fn authenticate_client(
        &self,
        id: &ClientId,
        secret: &str,
    ) -> std::result::Result<(), TokenFailure> {
        self.0.read(|conn, _| {
            let hash: [u8; 32] = conn
                .query_row(
                    "SELECT secret_hash FROM clients WHERE id = ?1",
                    [id],
                    |row| stored(row, "secret_hash"),
                )
                .optional()?
                .ok_or(TokenFailure::InvalidClient)?;
            if bool::from(hash.ct_eq(&digest(secret))) {
                Ok(())
            } else {
                Err(TokenFailure::InvalidClient)
            }
        })
    }

    pub(crate) fn mint(
        &self,
        id: &ClientId,
    ) -> std::result::Result<(AccessToken, i64), TokenFailure> {
        self.0.write(|tx, now| {
            let lifetime = TimeDelta::hours(1);
            let token = AccessToken(format!("oa_at_{}", self.0.ids.opaque()));
            tx.execute("DELETE FROM tokens WHERE expires_at <= ?1", [Millis(now)])?;
            tx.execute(
                "INSERT INTO tokens (token_hash, client_id, expires_at) VALUES (?1, ?2, ?3)",
                params![digest(&token.0), id, Millis(now + lifetime)],
            )?;
            Ok((token, lifetime.num_seconds()))
        })
    }
}
