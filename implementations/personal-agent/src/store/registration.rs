use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use chrono::TimeDelta;
use subtle::ConstantTimeEq;

use super::{Change, Failure, Result, Store, digest};
use crate::domain::{ClientId, Line, RegistrationId, ReturnAddress, Timestamp};

const MAX_ATTEMPTS: usize = 128;
const DECISION_WINDOW: TimeDelta = TimeDelta::minutes(10);
const EXCHANGE_WINDOW: TimeDelta = TimeDelta::seconds(60);

struct Attempt {
    return_address: ReturnAddress,
    name: Line,
    challenge: [u8; 32],
    until: Timestamp,
    approval: Option<Approval>,
}

struct Approval {
    change: Change,
    code_hash: [u8; 32],
}

#[derive(Clone)]
pub(crate) struct Registrations {
    store: Store,
    pending: Arc<Mutex<HashMap<RegistrationId, Attempt>>>,
}

impl Registrations {
    pub(crate) fn new(store: Store) -> Self {
        Self {
            store,
            pending: Arc::default(),
        }
    }

    fn with_pending<T>(
        &self,
        f: impl FnOnce(&mut HashMap<RegistrationId, Attempt>, Timestamp) -> Result<T>,
    ) -> Result<T> {
        let mut entries = self.pending.lock().map_err(|_| Failure::Internal)?;
        let now = self.store.0.clock().now();
        entries.retain(|_, entry| now < entry.until);
        f(&mut entries, now)
    }

    pub(crate) fn begin(
        &self,
        name: Line,
        return_address: ReturnAddress,
        challenge: [u8; 32],
    ) -> Result<(RegistrationId, Timestamp)> {
        self.with_pending(|entries, now| {
            if entries.len() >= MAX_ATTEMPTS {
                return Err(Failure::TooManyOpenRequests);
            }
            let id = RegistrationId::parse(self.store.0.ids.opaque()).ok_or(Failure::Internal)?;
            if entries.contains_key(&id) {
                return Err(Failure::Conflict);
            }
            let until = now + DECISION_WINDOW;
            entries.insert(
                id.clone(),
                Attempt {
                    name,
                    return_address,
                    challenge,
                    until,
                    approval: None,
                },
            );
            Ok((id, until))
        })
    }

    pub(crate) fn prompt(&self, id: &RegistrationId) -> Result<(String, String)> {
        self.with_pending(|entries, _| {
            let entry = entries
                .get(id)
                .filter(|e| e.approval.is_none())
                .ok_or(Failure::RequestUnavailable)?;
            Ok((
                entry.name.as_str().to_owned(),
                entry.return_address.as_str().to_owned(),
            ))
        })
    }

    pub(crate) fn decide(
        &self,
        id: &RegistrationId,
        change: Change,
        approve: bool,
    ) -> Result<(String, String, Option<String>)> {
        self.with_pending(|entries, now| {
            let entry = entries
                .get_mut(id)
                .filter(|e| e.approval.is_none())
                .ok_or(Failure::RequestUnavailable)?;
            let address = entry.return_address.as_str().to_owned();
            let name = entry.name.as_str().to_owned();
            let code = if approve {
                let code = self.store.0.ids.opaque();
                entry.approval = Some(Approval {
                    change,
                    code_hash: digest(&code),
                });
                entry.until = entry.until.min(now + EXCHANGE_WINDOW);
                Some(code)
            } else {
                entries.remove(id);
                None
            };
            Ok((name, address, code))
        })
    }

    pub(crate) fn exchange(
        &self,
        id: RegistrationId,
        code: &str,
        verifier: &str,
        address: &str,
    ) -> Result<(ClientId, String)> {
        let entry = self.with_pending(|entries, _| {
            let valid = entries.get(&id).is_some_and(|entry| {
                entry.return_address.as_str() == address
                    && entry.approval.as_ref().is_some_and(|approval| {
                        bool::from(
                            approval.code_hash.ct_eq(&digest(code))
                                & entry.challenge.ct_eq(&digest(verifier)),
                        )
                    })
            });
            if !valid {
                return Err(Failure::RequestUnavailable);
            }
            entries.remove(&id).ok_or(Failure::RequestUnavailable)
        })?;
        let client_id = ClientId::generated(self.store.0.ids.opaque());
        let approval = entry.approval.ok_or(Failure::Internal)?;
        let secret = self.store.register(
            &approval.change,
            &client_id,
            entry.name,
            entry.return_address,
        )?;
        Ok((client_id, secret))
    }
}
