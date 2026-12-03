use std::collections::HashMap;

use crate::{
    current::{self, Check, FailedCall, Plan, Settlement},
    domain::{Exclusion, PermissionId, Timestamp},
    model_owner::Model,
    store::{Attempt, Failure, Result, Store},
};

// The retry deadline is process-local. The empty reply's inputs survive a restart.
type Retries = HashMap<PermissionId, FailedCall>;

pub(crate) async fn run(store: &Store, model: &Model) {
    let mut changes = store.changes();
    let mut retries = Retries::new();
    loop {
        changes.borrow_and_update();
        let next = match scan(store, model, &mut retries).await {
            Ok(next) => next,
            Err(_) => Some(current::store_retry_at(store.refresh_clock().now())),
        };
        if let Some(at) = next {
            tokio::select! {
                _ = changes.changed() => {}
                () = store.refresh_clock().wait_until(at) => {}
            }
        } else {
            let _ = changes.changed().await;
        }
    }
}

async fn scan(store: &Store, model: &Model, retries: &mut Retries) -> Result<Option<Timestamp>> {
    let mut next = None;
    let ids = store.refresh_ids()?;
    retries.retain(|id, _| ids.contains(id));
    for id in ids {
        loop {
            let candidate = match store.candidate(&id) {
                Ok(candidate) => candidate,
                Err(Failure::Denied) => break,
                Err(error) => return Err(error),
            };
            match candidate.plan(retries.get(&id).copied()) {
                Plan::Wait(at) => {
                    next = Some(next.map_or(at, |old: Timestamp| old.min(at)));
                    break;
                }
                Plan::Nothing => break,
                Plan::Write => refresh(store, model, retries, &id).await?,
            }
        }
    }
    Ok(next)
}

async fn refresh(
    store: &Store,
    model: &Model,
    retries: &mut Retries,
    id: &PermissionId,
) -> Result<()> {
    let turn = model.background_turn().await;
    let mut work = match store.candidate(id) {
        Ok(candidate) => candidate,
        Err(Failure::Denied) => return Ok(()),
        Err(error) => return Err(error),
    };
    let prior_failure = retries.get(id).copied();
    if work.plan(prior_failure) != Plan::Write {
        return Ok(());
    }
    let details = &work.facts.permission.request.details;
    let notes = std::mem::take(&mut work.notes);
    let result = turn
        .write(
            id.as_str(),
            details.question.as_str(),
            details.purpose.as_str(),
            || Ok(notes),
        )
        .await;
    drop(turn);

    let settled_at = store.refresh_clock().now();
    let draft = result.as_ref().ok();
    let text = draft.and_then(|draft| draft.answer());
    let mut attempt = match (draft, &text) {
        (None, _) => Attempt::Failed,
        (Some(_), None) => Attempt::Empty,
        (Some(draft), Some(text)) => Attempt::Draft {
            draft,
            text,
            check: Check::Pending,
        },
    };
    let mut action = work.settle(attempt, settled_at);
    if let (Settlement::Check, Attempt::Draft { draft, text, .. }) = (action, attempt) {
        let turn = model.background_turn().await;
        if !store.check_still_due(&work, prior_failure, attempt, settled_at)? {
            return Ok(());
        }
        let removed: Vec<_> = work.facts.removed.iter().map(Exclusion::as_str).collect();
        let check = turn.check(id.as_str(), &removed, &draft.lines()).await;
        attempt = Attempt::Draft { draft, text, check };
        action = work.settle(attempt, settled_at);
    }
    if matches!(action, Settlement::Retry { .. }) {
        retries.insert(
            id.clone(),
            FailedCall {
                revision: work.revision(),
                at: settled_at,
            },
        );
    }
    // The guard judges this call with the failure held when it began. Given the one just noted,
    // it would find the write not due, and a first reply with no sentences would never be written.
    store.finish_call(&work, prior_failure, attempt, settled_at, action)
}
