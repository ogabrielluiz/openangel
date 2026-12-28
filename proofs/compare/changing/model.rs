//! The agent's model, as the player has it. It answers at once for a decision page. When the agent writes by itself, the
//! Drafter waits until the player answers.

use openangel_agent::ports::{
    CheckFuture, Checker, CitedSentence, DraftFuture, DraftNote, DraftOutput, Drafter, PortFailure,
    Verdict,
};
use std::{collections::BTreeSet, sync::Mutex};
use tokio::sync::oneshot;

pub(super) type Drafted = Result<DraftOutput, PortFailure>;

/// What the Checker says about a text of the agent's own.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Judged {
    Clear,
    Tells,
    NoVerdict,
}

/// A call of the Drafter that waits, because the agent writes by itself.
pub(super) struct Call {
    pub(super) question: String,
    pub(super) notes: BTreeSet<i64>,
    pub(super) reply: oneshot::Sender<Drafted>,
}

#[derive(Default)]
pub(super) struct Gate {
    /// The sentences of the next draft for a decision page
    pub(super) page: Option<Vec<(String, BTreeSet<i64>)>>,
    /// The notes that the last draft for a page was written from
    pub(super) page_notes: Option<BTreeSet<i64>>,
    pub(super) waiting: Option<Call>,
    /// What the Checker says about the text that was just written. It is gone once the agent has asked.
    pub(super) verdict: Option<Judged>,
}

#[derive(Default)]
pub(super) struct Model(pub(super) Mutex<Gate>);

pub(super) fn sentences(lines: Vec<(String, BTreeSet<i64>)>) -> DraftOutput {
    if lines.iter().all(|(_, notes)| notes.is_empty()) {
        return DraftOutput::File(lines.into_iter().map(|(text, _)| text).collect());
    }
    let cited = |(text, notes): (String, BTreeSet<i64>)| CitedSentence {
        text,
        notes: notes.into_iter().collect(),
    };
    DraftOutput::Model(lines.into_iter().map(cited).collect())
}

impl Drafter for Model {
    fn draft<'a>(
        &'a self,
        question: &'a str,
        _: &'a str,
        notes: &'a [DraftNote],
    ) -> DraftFuture<'a> {
        let notes = notes.iter().map(|note| note.number).collect();
        let (reply, drafted) = oneshot::channel();
        let mut gate = self.0.lock().unwrap();
        match gate.page.take() {
            Some(page) => {
                gate.page_notes = Some(notes);
                let _ = reply.send(Ok(sentences(page)));
            }
            None => {
                gate.waiting = Some(Call {
                    question: question.into(),
                    notes,
                    reply,
                })
            }
        }
        Box::pin(async { drafted.await.unwrap_or(Err(PortFailure::Unreachable)) })
    }
}

impl Checker for Model {
    fn check<'a>(&'a self, _: &'a [&'a str], sentences: &'a [&'a str]) -> CheckFuture<'a> {
        let judged = self
            .0
            .lock()
            .unwrap()
            .verdict
            .take()
            .unwrap_or(Judged::Clear);
        let lines = if judged == Judged::NoVerdict {
            0
        } else {
            sentences.len() as i64
        };
        let verdicts = (1..=lines).map(|sentence| Verdict {
            sentence,
            tells: judged == Judged::Tells && sentence == 1,
        });
        let verdicts = verdicts.collect();
        Box::pin(async { Ok(verdicts) })
    }
}
