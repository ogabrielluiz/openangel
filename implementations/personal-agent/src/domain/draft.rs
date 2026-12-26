use std::collections::{BTreeMap, BTreeSet};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::ports::{CitedSentence, DraftNote, DraftOutput};

use super::{AnswerText, Approval, Decision, RequestId, Sharing};

pub(crate) type NoteIds = BTreeSet<i64>;

/// Each text that the person refused, with the newest note it was written from.
pub(crate) type RefusedTexts = BTreeMap<String, i64>;

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Sentence {
    text: AnswerText,
    pub(crate) notes: NoteIds,
}

impl Sentence {
    pub(crate) fn as_str(&self) -> &str {
        self.text.as_str()
    }

    pub(crate) fn parse(raw: String) -> Option<Self> {
        if raw.trim() != raw
            || raw.contains("  ")
            || raw.chars().any(|c| c.is_whitespace() && c != ' ')
        {
            return None;
        }
        Some(Self {
            text: AnswerText::parse(raw)?,
            notes: NoteIds::new(),
        })
    }
}

#[derive(Clone, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) struct Exclusion {
    pub(crate) text: String,
    pub(crate) notes: NoteIds,
}

impl Exclusion {
    pub(crate) fn as_str(&self) -> &str {
        &self.text
    }

    pub(crate) fn id(&self) -> String {
        digest(self)
    }
}

/// A short name for exactly this value.
fn digest(value: &impl Serialize) -> String {
    let contents = Sha256::digest(serde_json::to_vec(value).expect("value serializes"));
    URL_SAFE_NO_PAD.encode(&contents[..12])
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Preview {
    pub(crate) revision: u64,
    pub(crate) inputs: NoteIds,
    pub(crate) exclusions: Vec<Exclusion>,
    pub(crate) mode: Sharing,
    pub(crate) draft: Option<Draft>,
}

impl Preview {
    /// A preview with no draft yet. What the person removed before stays out of it.
    pub(crate) fn new(inputs: NoteIds, exclusions: Vec<Exclusion>) -> Self {
        let mut preview = Self {
            revision: 0,
            inputs,
            exclusions,
            mode: Sharing::ShareOnce,
            draft: None,
        };
        preview.drop_draft();
        preview
    }

    /// Names exactly what the page shows. After a restore the same revision can hold another text.
    pub(crate) fn id(&self, request: &RequestId) -> String {
        format!("{}.{}.{}", request.as_str(), self.revision, digest(self))
    }

    /// Asks for another draft.
    pub(crate) fn restart(&mut self) {
        self.revision += 1;
        self.drop_draft();
    }

    /// Without a draft, the agent writes one. It has nothing to say if every note is taken out.
    fn drop_draft(&mut self) {
        let nothing_left = !self.inputs.is_empty() && self.allowed().is_empty();
        self.draft = nothing_left.then(Draft::empty);
    }

    pub(crate) fn allowed(&self) -> NoteIds {
        self.inputs
            .difference(&taken_out(&self.exclusions))
            .copied()
            .collect()
    }
}

/// What the person approved on the decision screen.
#[derive(Serialize)]
pub(crate) struct Approved<'a> {
    pub(crate) preview: &'a str,
    /// The older permission that the page named.
    pub(crate) replaces: Option<&'a str>,
    pub(crate) kept: &'a BTreeSet<usize>,
    pub(crate) mode: Sharing,
}

impl Approved<'_> {
    /// Names exactly this form. A browser sends the same one again when the person presses twice.
    pub(crate) fn id(&self) -> String {
        digest(self)
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Draft {
    sentences: Vec<Sentence>,
    pub(crate) written_from: NoteIds,
}

pub(crate) fn taken_out(removed: &[Exclusion]) -> NoteIds {
    removed
        .iter()
        .flat_map(|sentence| sentence.notes.iter().copied())
        .collect()
}

impl Draft {
    pub(crate) const MAX_SENTENCES: usize = 12;

    pub(crate) fn empty() -> Self {
        Self {
            sentences: Vec::new(),
            written_from: NoteIds::new(),
        }
    }

    pub(crate) fn from_output(output: DraftOutput, notes: &[DraftNote]) -> Option<Self> {
        let written_from: NoteIds = notes.iter().map(|note| note.number).collect();
        let sentences: Vec<_> = match output {
            DraftOutput::Model(lines) => {
                if lines.iter().any(|line| {
                    line.notes.is_empty()
                        || line.notes.iter().any(|note| !written_from.contains(note))
                        || mentions_note_number(&line.text)
                }) {
                    return None;
                }
                lines
            }
            DraftOutput::File(lines) => lines
                .into_iter()
                .map(|text| CitedSentence {
                    text,
                    notes: Vec::new(),
                })
                .collect(),
        };
        if sentences.len() > Self::MAX_SENTENCES {
            return None;
        }
        if !sentences.is_empty() {
            let text: Vec<_> = sentences.iter().map(|line| line.text.as_str()).collect();
            AnswerText::parse(text.join(" "))?;
        }
        let sentences = sentences
            .into_iter()
            .map(|line| {
                let mut sentence = Sentence::parse(line.text)?;
                sentence.notes = line.notes.into_iter().collect();
                Some(sentence)
            })
            .collect::<Option<_>>()?;
        Some(Self {
            sentences,
            written_from,
        })
    }

    /// A text that is already an answer, as one piece.
    pub(crate) fn whole(text: AnswerText, notes: NoteIds, written_from: NoteIds) -> Self {
        Self {
            sentences: vec![Sentence { text, notes }],
            written_from,
        }
    }

    pub(crate) fn sentences(&self) -> &[Sentence] {
        &self.sentences
    }

    pub(crate) fn kept(&self, indices: &BTreeSet<usize>) -> Option<Vec<bool>> {
        let count = self.sentences.len();
        if indices.last().is_some_and(|&index| index >= count) {
            return None;
        }
        Some((0..count).map(|index| indices.contains(&index)).collect())
    }

    pub(crate) fn excluded<'a>(&'a self, kept: &'a [bool]) -> impl Iterator<Item = Exclusion> + 'a {
        self.sentences
            .iter()
            .zip(kept.iter().copied())
            .filter(|(_, kept)| !*kept)
            .map(|(sentence, _)| Exclusion {
                text: sentence.as_str().to_owned(),
                notes: sentence.notes.clone(),
            })
    }

    pub(crate) fn select(
        &self,
        kept: &[bool],
        sharing: Sharing,
        mut removed: Vec<Exclusion>,
    ) -> Option<Decision> {
        let mut lines = Vec::new();
        let mut cited = NoteIds::new();
        for (sentence, selected) in self.sentences().iter().zip(kept) {
            if *selected {
                lines.push(sentence.as_str());
                cited.extend(&sentence.notes);
            }
        }
        removed.extend(self.excluded(kept));
        Some(Decision::Share {
            text: AnswerText::parse(lines.join(" "))?,
            sharing,
            source: Approval::Draft {
                written_from: self
                    .written_from
                    .difference(&taken_out(&removed))
                    .copied()
                    .collect(),
                removed,
                cited,
            },
        })
    }

    pub(crate) fn cited(&self) -> NoteIds {
        self.sentences
            .iter()
            .flat_map(|sentence| sentence.notes.iter().copied())
            .collect()
    }

    pub(crate) fn answer(&self) -> Option<AnswerText> {
        AnswerText::parse(self.lines().join(" "))
    }

    pub(crate) fn lines(&self) -> Vec<&str> {
        self.sentences.iter().map(Sentence::as_str).collect()
    }
}

fn mentions_note_number(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.match_indices("note").any(|(start, _)| {
        if lower[..start].ends_with(char::is_alphanumeric) {
            return false;
        }
        let tail = &lower[start + 4..];
        let tail = tail.strip_prefix('s').unwrap_or(tail);
        tail.trim_start_matches(|c: char| !c.is_alphanumeric())
            .starts_with(char::is_numeric)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(lines: Vec<String>) -> Option<Draft> {
        Draft::from_output(DraftOutput::File(lines), &[])
    }

    #[test]
    fn drafts_are_bounded_and_showable() {
        assert!(file(Vec::new()).unwrap().sentences.is_empty());
        assert_eq!(file(vec!["Soup.".into(); 12]).unwrap().lines().len(), 12);
        for input in [
            vec!["Soup.".into(); 13],
            vec!["Soup.\nCurry.".into()],
            vec!["Warm  soup.".into()],
            vec!["Soup\u{200b}.".into()],
            vec!["Soup\u{a0}today.".into()],
            vec![" Soup.".into()],
            vec!["Soup. ".into()],
            vec!["a".repeat(500), "b".repeat(500)],
        ] {
            assert!(file(input).is_none());
        }
    }
}
