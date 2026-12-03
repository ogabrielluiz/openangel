use std::{
    io::Write,
    sync::Arc,
    time::{Duration, Instant},
};

use tokio::{
    sync::{Semaphore, SemaphorePermit, watch},
    time::timeout,
};

use crate::{
    current::Check,
    domain::Draft,
    ports::{Checker, DraftNote, Drafter, PortFailure},
};

pub const DEFAULT_CALL_SECONDS: u64 = 120;

pub(crate) struct Model {
    port: Arc<dyn Drafter>,
    checker: Option<Arc<dyn Checker>>,
    turn: Semaphore,
    released: watch::Sender<()>,
    limit: Duration,
}

impl Model {
    pub(crate) fn new(
        port: Arc<dyn Drafter>,
        checker: Option<Arc<dyn Checker>>,
        limit: Duration,
    ) -> Self {
        Self {
            port,
            checker,
            turn: Semaphore::new(1),
            released: watch::Sender::new(()),
            limit,
        }
    }

    pub(crate) async fn page_turn(&self) -> Turn<'_> {
        Turn {
            permit: Some(self.turn.acquire().await.expect("model turn is open")),
            model: self,
        }
    }

    pub(crate) async fn background_turn(&self) -> Turn<'_> {
        // A released permit goes to queued page work before background work can take it.
        let mut released = self.released.subscribe();
        loop {
            if let Ok(permit) = self.turn.try_acquire() {
                return Turn {
                    permit: Some(permit),
                    model: self,
                };
            }
            released.changed().await.expect("model turn is open");
        }
    }
}

impl Turn<'_> {
    pub(crate) async fn write(
        &self,
        handle: &str,
        question: &str,
        purpose: &str,
        notes: impl FnOnce() -> Result<Vec<DraftNote>, ModelFailure>,
    ) -> Result<Draft, ModelFailure> {
        let started = Instant::now();
        let draft = async {
            let mut notes = notes()?;
            for note in &mut notes {
                note.text = crate::model::one_line(&note.text);
            }
            let raw = timeout(
                self.model.limit,
                self.model.port.draft(question, purpose, &notes),
            )
            .await
            .map_err(|_| ModelFailure::TimedOut)?
            .map_err(ModelFailure::Port)?;
            Draft::from_output(raw, &notes).ok_or(ModelFailure::OutsideRules)
        }
        .await;
        log_outcome(handle, &draft, started.elapsed());
        draft
    }
    pub(crate) async fn check(&self, handle: &str, removed: &[&str], sentences: &[&str]) -> Check {
        let started = Instant::now();
        let (result, outcome) = match &self.model.checker {
            Some(checker) => {
                match timeout(self.model.limit, checker.check(removed, sentences)).await {
                    Ok(Ok(verdicts)) => crate::current::judge(sentences.len(), &verdicts),
                    Ok(Err(_)) => (Check::Unsure, "failed"),
                    Err(_) => (Check::Unsure, "timed out"),
                }
            }
            None => (Check::Unsure, "cannot check"),
        };
        let seconds = started.elapsed().as_secs_f64();
        let count = sentences.len();
        let _ = writeln!(
            std::io::stderr(),
            "check {handle} {outcome} {seconds:.1}s {count} sentences"
        );
        result
    }
}

fn log_outcome(handle: &str, draft: &Result<Draft, ModelFailure>, elapsed: Duration) {
    let seconds = elapsed.as_secs_f64();
    let line = match draft {
        Ok(draft) => {
            let count = draft.sentences().len();
            format!("draft {handle} ready {seconds:.1}s {count} sentences")
        }
        Err(reason) => format!("draft {handle} failed {seconds:.1}s 0 sentences {reason}"),
    };
    let _ = writeln!(std::io::stderr(), "{line}");
}

pub(crate) struct Turn<'a> {
    permit: Option<SemaphorePermit<'a>>,
    model: &'a Model,
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        drop(self.permit.take());
        self.model.released.send_replace(());
    }
}

#[derive(Debug)]
pub(crate) enum ModelFailure {
    Port(PortFailure),
    TimedOut,
    OutsideRules,
    InputsUnavailable,
}

impl std::fmt::Display for ModelFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Port(reason) => reason.fmt(f),
            Self::TimedOut => f.write_str("timed out"),
            Self::OutsideRules => f.write_str("outside the draft rules"),
            Self::InputsUnavailable => f.write_str("draft inputs unavailable"),
        }
    }
}
