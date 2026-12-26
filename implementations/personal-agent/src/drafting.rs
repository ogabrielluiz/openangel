use std::{
    collections::{HashMap, hash_map::Entry},
    sync::{Arc, Mutex},
    time::Duration,
};

use tokio::{sync::watch, task::JoinHandle, time::timeout};

use crate::{
    current::Check,
    domain::{Draft, Exclusion, Permission, Preview, Request, RequestId, Sharing},
    model_owner::{Model, ModelFailure},
    ports::DraftNote,
    store::{Failure, Result, Store},
};

const PAGE_WAIT: Duration = Duration::from_millis(300);

#[derive(Clone)]
pub(crate) struct Drafting(Arc<Inner>);

struct Inner {
    store: Store,
    model: Arc<Model>,
    work: Mutex<HashMap<RequestId, Work>>,
}

struct Work {
    revision: u64,
    completion: watch::Receiver<()>,
    task: JoinHandle<()>,
}

impl Drop for Work {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub(crate) struct PreviewPage {
    pub(crate) request: Request,
    /// The permission that a yes replaces.
    pub(crate) older: Option<Permission>,
    pub(crate) state: PreviewState,
    pub(crate) mode: Sharing,
    pub(crate) exclusions: Vec<Exclusion>,
}

pub(crate) enum PreviewState {
    Writing,
    Ready(ReadyPreview),
    Failed,
}

pub(crate) struct ReadyPreview {
    pub(crate) id: String,
    pub(crate) draft: Draft,
    pub(crate) sources: Vec<DraftNote>,
}

impl Drafting {
    pub(crate) fn new(store: Store, model: Arc<Model>) -> Self {
        Self(Arc::new(Inner {
            store,
            model,
            work: Mutex::new(HashMap::new()),
        }))
    }

    pub(crate) async fn open(&self, id: &RequestId) -> Result<PreviewPage> {
        self.show(id, false).await
    }

    pub(crate) async fn retry(&self, id: &RequestId) -> Result<PreviewPage> {
        self.show(id, true).await
    }

    async fn show(&self, id: &RequestId, retry: bool) -> Result<PreviewPage> {
        let (mut request, mut preview, completion) = {
            let mut work = self.0.work.lock().expect("draft work mutex poisoned");
            let (request, preview) = self.0.store.request_and_preview(id)?;
            let (request, preview) = match preview {
                Some(preview) => (request, preview),
                None => self.0.store.begin_preview(id)?,
            };
            let completion = if preview.draft.is_none() {
                let job = match work.entry(id.clone()) {
                    Entry::Vacant(entry) => entry.insert(self.start(&request, &preview)),
                    Entry::Occupied(mut entry) => {
                        let current = entry.get();
                        if current.revision != preview.revision
                            || (retry && current.completion.has_changed().is_err())
                        {
                            entry.insert(self.start(&request, &preview));
                        }
                        entry.into_mut()
                    }
                };
                Some(job.completion.clone())
            } else {
                None
            };
            (request, preview, completion)
        };
        let mut failed = None;
        if let Some(mut completion) = completion {
            let _ = timeout(PAGE_WAIT, completion.changed()).await;
            if completion.has_changed().is_err() {
                failed = Some(preview.revision);
            }
            let (latest_request, latest) = self.0.store.request_and_preview(id)?;
            request = latest_request;
            preview = latest.ok_or(Failure::Internal)?;
        }
        let shown = preview.id(id);
        let state = match preview.draft.take() {
            Some(draft) => PreviewState::Ready(ReadyPreview {
                id: shown,
                draft,
                sources: self.0.store.preview_sources(&preview.allowed())?,
            }),
            None if failed == Some(preview.revision) => PreviewState::Failed,
            None => PreviewState::Writing,
        };
        Ok(PreviewPage {
            older: self.0.store.older_permission(&request)?,
            request,
            state,
            mode: preview.mode,
            exclusions: preview.exclusions,
        })
    }

    fn start(&self, request: &Request, preview: &Preview) -> Work {
        let store = self.0.store.clone();
        let model = self.0.model.clone();
        let id = request.id.clone();
        let details = request.details.clone();
        let revision = preview.revision;
        let exclusions = preview.exclusions.clone();
        let (complete, completion) = watch::channel(());
        let task = tokio::spawn(async move {
            let _complete_on_drop = complete;
            let turn = model.page_turn().await;
            let draft = turn
                .write(
                    id.as_str(),
                    details.question.as_str(),
                    details.purpose.as_str(),
                    || {
                        store
                            .pending_inputs(&id, revision)
                            .map_err(|_| ModelFailure::InputsUnavailable)
                    },
                )
                .await;
            let Ok(draft) = draft else { return };
            if !exclusions.is_empty() && !draft.sentences().is_empty() {
                let removed: Vec<_> = exclusions.iter().map(Exclusion::as_str).collect();
                if turn.check(id.as_str(), &removed, &draft.lines()).await != Check::Clear {
                    return;
                }
            }
            let _ = store.finish_preview(&id, revision, draft);
        });
        Work {
            revision,
            completion,
            task,
        }
    }

    pub(crate) async fn sweep_ended(&self) {
        let mut changes = self.0.store.changes();
        loop {
            self.0
                .work
                .lock()
                .expect("draft work mutex poisoned")
                .retain(|id, _| {
                    !matches!(
                        self.0.store.check_request_open(id),
                        Err(Failure::RequestUnavailable)
                    )
                });
            let _ = changes.changed().await;
        }
    }
}
