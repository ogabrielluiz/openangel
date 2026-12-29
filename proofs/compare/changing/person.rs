//! What the person does in a history: they decide on a request, change or stop a permission, and answer the agent's questions.

use super::*;
use serde_json::Value;

impl Play {
    // ---- Asking and deciding

    /// The agent is not writing by itself, so it can write a draft for a page.
    pub(super) fn free(&self) -> bool {
        self.writing.is_none() && self.model.0.lock().unwrap().waiting.is_none()
    }

    fn terms(&mut self) -> (i64, Terms) {
        let lasts = *self.dice.pick(&[1, 1, 60, 60, 3600]).unwrap();
        (lasts, Terms::new(lasts, 600))
    }

    /// The company asks, and the person opens the page if the agent is free to write a draft for it.
    pub(super) async fn ask(&mut self, company: usize) {
        let (lasts, terms) = self.terms();
        let mut reply = self
            .server
            .http
            .ask(
                Some(&self.tokens[company]),
                COMPANIES[company].ask_body(terms),
            )
            .await;
        if reply.status == 401 {
            self.token(company).await;
            reply = self
                .server
                .http
                .ask(
                    Some(&self.tokens[company]),
                    COMPANIES[company].ask_body(terms),
                )
                .await;
        }
        if reply.status != 201 {
            assert_eq!(reply.status, 429);
            return;
        }
        let handle = field(&reply.body, "request");
        let decide_by = time(&reply.body["decideBy"]).timestamp_millis();
        self.open.push(Open {
            company,
            handle,
            lasts: lasts * 1000,
            decide_by,
            page: None,
        });
        if self.free() {
            self.look(self.open.len() - 1).await;
        }
    }

    /// Sentences for a decision page that is written from these notes.
    fn page_lines(
        &mut self,
        company: usize,
        notes: &BTreeSet<i64>,
    ) -> Vec<(String, BTreeSet<i64>)> {
        let count = if self.dice.chance(35) { 2 } else { 1 };
        let cites = !self.dice.chance(15);
        let notes: Vec<i64> = notes.iter().copied().collect();
        let mut lines = Vec::new();
        for _ in 0..count {
            let mut cited = BTreeSet::new();
            if cites {
                cited.extend(self.dice.pick(&notes));
                if self.dice.chance(30) {
                    cited.extend(self.dice.pick(&notes));
                }
            }
            let known = self.known_texts(company);
            let text = match self.dice.pick(&known) {
                Some(text) if count == 1 && self.dice.chance(35) => text.clone(),
                _ => self.new_text(),
            };
            lines.push((text, cited));
        }
        lines
    }

    pub(super) fn new_text(&mut self) -> String {
        self.texts += 1;
        let start = *self
            .dice
            .pick(&[
                "I'd like \"<fish> & chips\", dish", // with each sign that a page has to escape
                "Eu gosto do prato",
                "好きな料理は",
                "Curry 🍛, dish",
            ])
            .unwrap();
        format!("{start} {}.", self.texts)
    }

    /// An open request to this company whose page still counts and has a draft of one sentence that fits.
    pub(super) fn page_of(&self, company: usize, fits: impl Fn(&str) -> bool) -> Option<usize> {
        self.open.iter().position(|open| {
            let page = open
                .page
                .as_ref()
                .filter(|page| open.company == company && !page.stale);
            page.is_some_and(|page| matches!(page.lines.as_slice(), [(text, _)] if fits(text)))
        })
    }

    /// Texts that the person can have seen for this question: the ones they refused, those that wait and those shared.
    pub(super) fn known_texts(&self, company: usize) -> Vec<String> {
        let topic = &self.topics[company];
        let mut texts: Vec<String> = topic
            .refused
            .iter()
            .map(|refusal| refusal.text.clone())
            .collect();
        if let Some(at) = self.newest_of(company) {
            let permission = &self.permissions[at];
            texts.extend(permission.seen.last().map(|seen| seen.waiting.text.clone()));
            texts.extend(
                permission
                    .versions
                    .last()
                    .map(|version| version.text.clone()),
            );
        }
        texts
    }

    /// Opens the page of an open request, or reloads it.
    pub(super) async fn look(&mut self, at: usize) {
        let handle = self.open[at].handle.clone();
        let company = self.open[at].company;
        let (inputs, exclusions, old) = match &self.open[at].page {
            Some(page) => (
                page.inputs.clone(),
                page.exclusions.clone(),
                Some(page.lines.clone()),
            ),
            None => (
                self.held_notes.clone(),
                self.topics[company].removed.clone(),
                None,
            ),
        };
        let lines = self
            .draft_page(
                at,
                &format!("/openangel/connect/{handle}"),
                None,
                &inputs,
                &exclusions,
            )
            .await;
        let Some((markup, drafted)) = lines else {
            return;
        };
        let lines = match (drafted, old) {
            (Some(lines), _) => lines,
            // It has nothing to say if every note is taken out.
            _ if inputs.is_subset(&taken_out(&exclusions)) => Vec::new(),
            (None, Some(lines)) => lines,
            _ => panic!("the agent did not ask for a draft of a page"),
        };
        // The person can leave out each note that the draft may say.
        let offered = fields_in(&markup, "exclude")
            .iter()
            .map(|note| note.parse().unwrap())
            .collect();
        if inputs
            .difference(&taken_out(&exclusions))
            .copied()
            .collect::<BTreeSet<i64>>()
            != offered
        {
            self.played.tally("a page with other notes than the books");
        }
        self.open[at].page = Some(Page::new(markup, inputs, exclusions, lines));
    }

    /// Visits a page that can make the agent write a draft. Returns the page and the sentences of the draft if it wrote one.
    async fn draft_page(
        &mut self,
        at: usize,
        path: &str,
        form: Option<String>,
        inputs: &BTreeSet<i64>,
        exclusions: &[Removal],
    ) -> Option<(String, Option<Vec<(String, BTreeSet<i64>)>>)> {
        let company = self.open[at].company;
        let allowed: BTreeSet<i64> = inputs.difference(&taken_out(exclusions)).copied().collect();
        let lines = self.page_lines(company, &allowed);
        self.model.0.lock().unwrap().page = Some(lines.clone());
        let method = if form.is_some() {
            Method::POST
        } else {
            Method::GET
        };
        let shown = self.browser.visit(&self.server, method, path, form).await;
        settle().await;
        let written_from = {
            let mut gate = self.model.0.lock().unwrap();
            gate.page = None;
            gate.page_notes.take()
        };
        if shown.status != 200 || field_in(&shown.markup, "preview").is_none() {
            self.open.remove(at);
            return None;
        }
        let drafted = written_from.map(|notes| {
            if notes != allowed {
                self.played.tally("a page with other notes than the books");
            }
            lines
        });
        Some((shown.markup, drafted))
    }

    /// The person leaves a note out of the draft, or puts a sentence back.
    pub(super) async fn redraft(&mut self, at: usize) {
        let path = format!("/openangel/connect/{}", self.open[at].handle);
        // A page that a yes to the same question has passed by would not count the press.
        let Some(page) = self.open[at].page.as_ref().filter(|page| !page.stale) else {
            return;
        };
        let (inputs, mut exclusions) = (page.inputs.clone(), page.exclusions.clone());
        let allowed: Vec<i64> = inputs
            .difference(&taken_out(&exclusions))
            .copied()
            .collect();
        let mut chosen = vec![("mode", "current".to_owned())];
        chosen.extend((0..page.lines.len()).map(|line| ("keep", line.to_string())));
        let left_out = fields_in(&page.markup, "put-back");
        let put_back = self.dice.pick(&left_out);
        match put_back.filter(|_| self.dice.chance(50)) {
            Some(id) => {
                exclusions.remove(left_out.iter().position(|other| other == id).unwrap());
                chosen.push(("put-back", id.clone()));
            }
            None => {
                let Some(&note) = self.dice.pick(&allowed).filter(|_| allowed.len() > 1) else {
                    return;
                };
                exclusions.push(Removal {
                    text: self.notes[note as usize - 1].clone(),
                    notes: [note].into(),
                });
                chosen.push(("exclude", note.to_string()));
                chosen.push(("decision", "redraft".to_owned()));
            }
        }
        let form = filled_form(&page.markup, &path, &chosen);
        let Some((markup, drafted)) = self
            .draft_page(at, &path, Some(form), &inputs, &exclusions)
            .await
        else {
            return;
        };
        let lines = drafted.unwrap_or_default(); // There is none if nothing is left to say.
        self.open[at].page = Some(Page::new(markup, inputs, exclusions, lines));
        self.played.tally("redraft");
    }

    /// The person says yes on the decision page, to the draft as it is or with a sentence taken out.
    pub(super) async fn share_page(&mut self, at: usize) {
        let path = format!("/openangel/connect/{}", self.open[at].handle);
        let company = self.open[at].company;
        let older = self
            .newest_of(company)
            .map(|newest| self.permissions[newest].id.clone());
        let Some(page) = self.open[at]
            .page
            .as_ref()
            .filter(|page| !page.lines.is_empty())
        else {
            return;
        };
        // A page that is out of date would make the agent draft again, which it can't do while it writes.
        let out_of_date = page.stale
            || page
                .replaces
                .as_ref()
                .is_some_and(|replaces| Some(replaces) != older.as_ref());
        if !self.free() && (out_of_date || page.replaces.is_none() && older.is_some()) {
            return;
        }
        let mode = match self.dice.below(100) {
            0..84 => "unseen",
            84..96 => "seen",
            _ => "once",
        };
        let untick = if page.lines.len() > 1 && self.dice.chance(50) {
            Some(self.dice.below(page.lines.len() as u64) as usize)
        } else {
            None
        };
        let how_long = if mode == "once" { "once" } else { "current" };
        let mut chosen = vec![
            ("decision", "share".to_owned()),
            ("mode", how_long.to_owned()),
        ];
        if mode == "seen" {
            chosen.push(("see-first", "yes".to_owned()));
        }
        let kept = (0..page.lines.len()).filter(|line| Some(*line) != untick);
        chosen.extend(kept.map(|line| ("keep", line.to_string())));
        let form = filled_form(&page.markup, &path, &chosen);
        let mut removed = page.exclusions.clone();
        let mut lines = Vec::new();
        let mut cited = BTreeSet::new();
        for (index, (text, notes)) in page.lines.iter().enumerate() {
            if Some(index) == untick {
                removed.push(Removal {
                    text: text.clone(),
                    notes: notes.clone(),
                });
            } else {
                lines.push(text.as_str());
                cited.extend(notes);
            }
        }
        let text = lines.join(" ");
        let inputs = page.inputs.clone();
        let shown = self
            .browser
            .visit(&self.server, Method::POST, &path, Some(form))
            .await;
        let Some((_, id)) = shown.refresh.split_once("permission=") else {
            self.played.tally("a yes that the agent did not count");
            if let Some(page) = &mut self.open[at].page {
                page.stale = true;
            }
            return;
        };
        let written_from = inputs.difference(&taken_out(&removed)).copied().collect();
        let written = Written {
            text,
            from: self.number(written_from),
            cited,
        };
        if untick.is_some() {
            self.played.tally("a yes with a sentence taken out");
        }
        self.shared(at, id.to_owned(), mode, written, false, removed)
            .await;
    }

    /// The person says yes with words of their own.
    pub(super) async fn share_typed(&mut self, at: usize) {
        let handle = self.open[at].handle.clone();
        let company = self.open[at].company;
        let (mode, sharing) = if self.dice.chance(80) {
            ("unseen", Sharing::KeepCurrentUnseen)
        } else {
            ("seen", Sharing::KeepCurrent)
        };
        let known = self.known_texts(company);
        let text = match self.dice.pick(&known) {
            Some(text) if self.dice.chance(40) => text.clone(),
            _ => self.new_text(),
        };
        let body = json!({"decision": "share", "text": text, "mode": sharing});
        let reply = self.server.http.decide(&handle, body).await;
        if reply.status != 200 {
            self.open.remove(at);
            return;
        }
        let id = permission_from(&destination(reply));
        let removed = self.topics[company].removed.clone();
        let from = self.number(
            self.held_notes
                .difference(&taken_out(&removed))
                .copied()
                .collect(),
        );
        let written = Written {
            text,
            from,
            cited: BTreeSet::new(),
        };
        self.shared(at, id, mode, written, true, removed).await;
    }

    /// What a yes does to the books.
    async fn shared(
        &mut self,
        at: usize,
        id: String,
        mode: &'static str,
        written: Written,
        typed: bool,
        removed: Vec<Removal>,
    ) {
        let request = self.open.remove(at);
        let company = request.company;
        for older in 0..self.permissions.len() {
            if self.permissions[older].company == company && !self.permissions[older].ended {
                self.ends(older);
            }
        }
        // Rule 5: the earlier requests for the same question end, and what was removed stays out of the later ones.
        let mut index = 0;
        self.open.retain_mut(|other| {
            let earlier = index < at;
            index += 1;
            if other.company != company {
                return true;
            }
            if let Some(page) = &mut other.page {
                let missing: Vec<_> = removed
                    .iter()
                    .filter(|one| !page.exclusions.contains(one))
                    .cloned()
                    .collect();
                page.stale |= !missing.is_empty();
                page.exclusions.extend(missing);
            }
            !earlier
        });
        self.topics[company].removed = removed.clone();
        // Rule 5: what the person refused goes on counting, until they approve that text (rule 10).
        let refused = self.topics[company].still_refused();
        let events = refused.map(Refusal::event).collect();
        self.permissions.push(Permission {
            id,
            company,
            handle: request.handle,
            mode,
            lasts: request.lasts,
            decide_by: request.decide_by,
            read: false,
            read_stored: false,
            events,
            versions: Vec::new(),
            at: 0,
            stored: 0,
            sent: 0,
            removed,
            ended: false,
            seen: Vec::new(),
        });
        let at = self.permissions.len() - 1;
        self.approved(at, written, typed);
        self.noticed().await;
        if self.dice.chance(85) {
            self.read(at, None).await;
            if self.dice.chance(60) {
                self.read(at, Some(1)).await;
            }
        }
    }

    // ---- What the person does with a permission

    pub(super) async fn revise(&mut self, at: usize) {
        let permission = &self.permissions[at];
        let (id, company) = (permission.id.clone(), permission.company);
        let over = permission.ended || permission.mode == "once" || permission.is_lost(self.now());
        let known = self.known_texts(company);
        let text = match self.dice.pick(&known) {
            Some(text) if self.dice.chance(40) => text.clone(),
            _ => self.new_text(),
        };
        let reply = self
            .server
            .http
            .owner(
                Method::POST,
                &format!("/owner/answers/{id}"),
                json!({"text": text}),
            )
            .await;
        match reply.status {
            200 => {}
            404 if over => return,
            other => panic!("a typed text got {other}"),
        }
        assert_eq!(
            reply.body["version"],
            self.permissions[at].versions.len() + 1,
            "the books lack a version"
        );
        let from = self.number(self.allowed(at));
        self.approved(
            at,
            Written {
                text,
                from,
                cited: BTreeSet::new(),
            },
            true,
        );
        self.noticed().await;
    }

    pub(super) async fn set_aside(&mut self, at: usize) {
        let permission = &self.permissions[at];
        let over = permission.ended || permission.mode == "once";
        let path = format!("/owner/answers/{}", permission.id);
        let reply = self
            .server
            .http
            .owner(Method::DELETE, &path, Value::Null)
            .await;
        match reply.status {
            204 => {}
            404 if over => return,
            other => panic!("setting an answer aside got {other}"),
        }
        self.event(at, "setsAside".into());
        self.permissions[at].seen.clear();
        self.noticed().await;
    }

    pub(super) async fn stop(&mut self, at: usize) {
        let permission = &self.permissions[at];
        let (over, company) = (permission.ended, permission.company);
        let path = format!("/owner/permissions/{}", permission.id);
        let reply = self
            .server
            .http
            .owner(Method::DELETE, &path, Value::Null)
            .await;
        let newest = self.newest_of(company).unwrap();
        match reply.status {
            204 => {}
            409 if over && self.permissions[newest].stored > 0 => return, // The newer one goes on.
            other => panic!("a stop got {other}"),
        }
        // A press on an ended permission reaches the newer one if the store has lost that.
        self.ends(if over { newest } else { at });
        self.noticed().await;
    }

    /// The person presses a button beside a text that waited when they opened the page.
    pub(super) async fn press(&mut self, at: usize) {
        let count = self.permissions[at].seen.len();
        if count == 0 {
            return;
        }
        let stale = count > 1 && self.dice.chance(25);
        let index = if stale {
            self.dice.below(count as u64 - 1) as usize
        } else {
            count - 1
        };
        let Seen { waiting, from } = self.permissions[at].seen[index].clone();
        let action = if self.dice.chance(40) {
            "send"
        } else {
            waiting.no
        };
        let shown = self.browser.press(&self.server, &waiting, action).await;
        let company = self.permissions[at].company;
        let newest = self.newest_of(company).unwrap();
        if action == "send" {
            let version = self.version_of(&self.permissions[at].id);
            let next = self.permissions[at].versions.len() + 1;
            if version.is_some_and(|newest| newest.number == next) {
                let cited = BTreeSet::new();
                self.approved(
                    at,
                    Written {
                        text: waiting.text,
                        from,
                        cited,
                    },
                    false,
                );
                self.played.tally("a text that waited was sent");
                self.noticed().await;
            }
            return;
        }
        // A refusal always counts (rules 10 and 15).
        let counted = shown.status == 303
            || shown
                .markup
                .contains("Your agent will not use that text from now on.")
            || shown.markup.contains("You are sharing that text now.");
        assert!(counted, "a refusal got {}", shown.status);
        // The same words can wait again, written from other notes.
        let again = self.permissions[newest]
            .seen
            .last()
            .filter(|last| last.waiting.text == waiting.text && last.from != from);
        let again = again.map(|last| last.from);
        self.refuses(newest, &waiting.text, from);
        if let Some(from) = again {
            self.refuses(newest, &waiting.text, from);
        }
        // The page of a lost text says that a no sets the answer aside, and the agent said that it is done.
        if action == "aside" && shown.status == 303 {
            self.event(at, "setsAside".into());
            self.played
                .tally("a no beside a lost text set the answer aside");
        }
        self.permissions[at]
            .seen
            .retain(|other| other.waiting.text != waiting.text);
        self.noticed().await;
        // The person can still say yes to the same words, on a page that they opened before.
        let same = self.page_of(company, |text| text == waiting.text);
        if let Some(open) = same.filter(|_| self.dice.chance(60)) {
            self.share_page(open).await;
            self.played
                .tally("a yes tried on words that the person had just refused");
            let newest = self.newest_of(company).unwrap();
            self.carry_on(newest, 30).await;
        }
    }

    /// The person opens the page of a permission, and may find a text that waits.
    pub(super) async fn open_permission(&mut self, at: usize) {
        let id = self.permissions[at].id.clone();
        let Some(waiting) = self.browser.waiting(&self.server, &id).await else {
            return;
        };
        // Only on the page of a lost text may a refused one wait for the person (rules 10 and 15).
        let lost = waiting.no == "aside";
        let refused = self.topics[self.permissions[at].company]
            .still_refused()
            .any(|refusal| refusal.text == waiting.text);
        assert!(lost || !refused, "a refused text waits for the person");
        let mut seen = self.permissions[at].seen.iter();
        if seen.any(|seen| seen.waiting == waiting) {
            return;
        }
        // What it was written from is in the books. The page of a lost text has the last one that the store has.
        let from = if lost {
            let last = self.permissions[at].last_stored();
            last.filter(|last| last.text == waiting.text)
                .map(|last| last.from)
        } else {
            let held = (waiting.id.clone(), waiting.text.clone());
            self.held.get(&held).copied()
        };
        let text = &waiting.text;
        let from = from.unwrap_or_else(|| panic!("the books have another text here than {text}"));
        self.permissions[at].seen.push(Seen { waiting, from });
    }
}
