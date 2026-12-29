//! Plays random histories on the whole public personal agent. For each text that the agent finishes writing for a permission
//! that is kept current, it writes down all that has happened to that permission, as a case, and whether the text took effect
//! by itself. After a tab follows what the player knows about that. It is there for the cases in which the program says
//! something else, and need not be the reason. agents.py puts the path of the checkout in and compiles this.
//!
//! What has happened is kept in the player's own books: what the person did and the agent took, the reads that say what
//! arrived, the restores, and each text that the agent let take effect or showed to the person. Only what the agent did with
//! a text is read from its store. All times are in milliseconds.
//!
//! model.rs has the agent's model, person.rs what the person does, and store.rs what the player reads from the store.

mod browser;
mod model;
mod person;
mod player;
mod store;
#[path = "CHECKOUT/implementations/personal-agent/tests/recorder/support/mod.rs"]
#[allow(dead_code)]
mod support;

use browser::{Browser, Waiting, draft_in, field_in, fields_in, filled_form};
use chrono::TimeDelta;
use model::{Drafted, Judged, Model, sentences};
use openangel_agent::ports::{Clock, DraftOutput, PortFailure};
use player::{Dice, Played, hexadecimal, settle};
use reqwest::Method;
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
    time::Duration,
};
use support::*;
use tokio::sync::oneshot;

// ---- The books

/// A sentence that the person removed, and the notes behind it.
#[derive(Clone, PartialEq)]
struct Removal {
    text: String,
    notes: BTreeSet<i64>,
}

fn taken_out(removed: &[Removal]) -> BTreeSet<i64> {
    removed
        .iter()
        .flat_map(|removal| removal.notes.iter().copied())
        .collect()
}

/// A text, the number for what it was written from, and the notes that it cites.
#[derive(Clone)]
struct Written {
    text: String,
    from: u64,
    cited: BTreeSet<i64>,
}

/// A text that the person has seen waiting, and the number for what it was written from.
#[derive(Clone)]
struct Seen {
    waiting: Waiting,
    from: u64,
}

struct Permission {
    id: String,
    company: usize,
    handle: String,
    mode: &'static str,
    lasts: i64,
    /// Rule 2 removes it then if no read has been answered.
    decide_by: i64,
    read: bool,
    /// Whether the store has a read of it. An old copy can lack that.
    read_stored: bool,
    events: Vec<String>,
    /// Every version, the first one first
    versions: Vec<Written>,
    /// When the newest version took effect
    at: i64,
    /// The highest version that the store has, unless the permission is lost
    stored: usize,
    /// The highest version that the company was sent
    sent: usize,
    removed: Vec<Removal>,
    ended: bool,
    /// The texts that waited when the person opened the page, the newest one last
    seen: Vec<Seen>,
}

impl Permission {
    /// The newest version that the store has, unless the permission is lost.
    fn last_stored(&self) -> Option<&Written> {
        self.versions[..self.stored].last()
    }

    /// The store lacks it, or has no read of it although `decide_by` has come, so that the agent removes it (rule 2).
    fn is_lost(&self, now: i64) -> bool {
        self.stored == 0 || !self.read_stored && now >= self.decide_by
    }
}

/// A decision page that the person has open.
struct Page {
    markup: String,
    /// The notes that there were when the page was first opened
    inputs: BTreeSet<i64>,
    exclusions: Vec<Removal>,
    lines: Vec<(String, BTreeSet<i64>)>,
    /// The older permission that the page names
    replaces: Option<String>,
    /// A yes to the same question has added removals since, so the page has to be opened again.
    stale: bool,
}

impl Page {
    fn new(
        markup: String,
        inputs: BTreeSet<i64>,
        exclusions: Vec<Removal>,
        lines: Vec<(String, BTreeSet<i64>)>,
    ) -> Self {
        let texts = lines.iter().map(|(text, _)| text);
        assert!(
            draft_in(&markup).iter().eq(texts),
            "the page has another draft than the books"
        );
        Self {
            replaces: field_in(&markup, "replaces"),
            markup,
            inputs,
            exclusions,
            lines,
            stale: false,
        }
    }
}

/// A request that the person hasn't decided on.
struct Open {
    company: usize,
    handle: String,
    lasts: i64,
    decide_by: i64,
    page: Option<Page>,
}

/// A text that the person refused.
struct Refusal {
    text: String,
    from: u64,
    /// The person has approved the text since (rule 10).
    ended: bool,
}

impl Refusal {
    fn event(&self) -> String {
        format!("refuses {} {}", hexadecimal(&self.text), self.from)
    }
}

/// What a company's question has left behind.
#[derive(Default)]
struct Topic {
    /// What the person removed from the last answer that they shared
    removed: Vec<Removal>,
    /// Those that have ended stay here, because the person can still meet or type such a text (`known_texts`).
    refused: Vec<Refusal>,
}

impl Topic {
    fn still_refused(&self) -> impl Iterator<Item = &Refusal> {
        self.refused.iter().filter(|refusal| !refusal.ended)
    }
}

struct Backup {
    store: Vec<u8>,
    notes: BTreeSet<i64>,
    /// `stored` and `read_stored` of each permission
    stored: Vec<(usize, bool)>,
}

struct Writing {
    permission: usize,
    began: usize,
    /// The last row of the history when the agent began
    row: i64,
    notes: BTreeSet<i64>,
    reply: oneshot::Sender<Drafted>,
}

const COMPANIES: [Fixture; 2] = [BENTO, TIFFIN];
const MOST_NOTES: usize = 40;
const MINUTE: i64 = 60_000;

struct Play {
    server: Server,
    model: Arc<Model>,
    dice: Dice,
    secrets: Vec<String>,
    tokens: Vec<String>,
    browser: Browser,
    /// Every note, by its number less one
    notes: Vec<String>,
    /// The numbers of the notes that the store has
    held_notes: BTreeSet<i64>,
    /// A number for each set of notes that a text can be written from
    numbers: BTreeMap<BTreeSet<i64>, u64>,
    open: Vec<Open>,
    permissions: Vec<Permission>,
    topics: [Topic; 2],
    backups: Vec<Backup>,
    writing: Option<Writing>,
    /// The agent's id for each text that it held back, its words, and the number for what it was written from
    held: BTreeMap<(String, String), u64>,
    texts: u64,
    played: Played,
}

impl Play {
    async fn start(seed: u64) -> Self {
        let model = Arc::new(Model::default());
        let server = Server::start_without_notes(
            model.clone(),
            Some(model.clone()),
            Duration::from_secs(60),
            true,
        )
        .await;
        let mut secrets = Vec::new();
        for company in &COMPANIES {
            secrets.push(company.register(&server.http).await);
        }
        let mut play = Self {
            server,
            model,
            dice: Dice(seed),
            secrets,
            tokens: vec![String::new(); COMPANIES.len()],
            browser: Browser::default(),
            notes: Vec::new(),
            held_notes: BTreeSet::new(),
            numbers: BTreeMap::new(),
            open: Vec::new(),
            permissions: Vec::new(),
            topics: Default::default(),
            backups: Vec::new(),
            writing: None,
            held: BTreeMap::new(),
            texts: 0,
            played: Played::default(),
        };
        for _ in 0..3 {
            play.add_note().await;
        }
        play.back_up(); // from before the first request
        play
    }

    fn now(&self) -> i64 {
        self.server.clock.now().timestamp_millis()
    }

    fn number(&mut self, notes: BTreeSet<i64>) -> u64 {
        let next = self.numbers.len() as u64;
        *self.numbers.entry(notes).or_insert(next)
    }

    /// The notes that an answer to this permission may say now.
    fn allowed(&self, permission: usize) -> BTreeSet<i64> {
        self.held_notes
            .difference(&taken_out(&self.permissions[permission].removed))
            .copied()
            .collect()
    }

    fn newest_of(&self, company: usize) -> Option<usize> {
        self.permissions
            .iter()
            .rposition(|permission| permission.company == company)
    }

    fn event(&mut self, permission: usize, event: String) {
        self.played.tally(event.split(' ').next().unwrap());
        self.permissions[permission].events.push(event);
    }

    /// The person approves a text, which becomes the next version.
    fn approved(&mut self, permission: usize, written: Written, typed: bool) {
        let now = self.now();
        let event = format!(
            "approves {} {} {now} {}",
            hexadecimal(&written.text),
            written.from,
            u8::from(typed)
        );
        self.event(permission, event);
        let permission = &mut self.permissions[permission];
        let refused = &mut self.topics[permission.company].refused;
        refused
            .iter_mut()
            .filter(|refusal| refusal.text == written.text)
            .for_each(|refusal| refusal.ended = true);
        permission.versions.push(written);
        permission.stored = permission.versions.len();
        permission.at = now;
        permission.seen.clear();
    }

    fn ends(&mut self, permission: usize) {
        self.event(permission, "ends".into());
        self.permissions[permission].ended = true;
    }

    fn refuses(&mut self, permission: usize, text: &str, from: u64) {
        let refusal = Refusal {
            text: text.into(),
            from,
            ended: false,
        };
        self.event(permission, refusal.event());
        let company = self.permissions[permission].company;
        self.topics[company].refused.push(refusal);
    }

    // ---- The company

    async fn token(&mut self, company: usize) {
        let reply = self
            .server
            .http
            .token(COMPANIES[company].id, &self.secrets[company])
            .await;
        self.tokens[company] = field(&reply.expect(200).body, "access_token");
    }

    async fn read_as(&mut self, company: usize, path: &str) -> Exchange {
        let reply = self
            .server
            .http
            .read(path, Some(&self.tokens[company]))
            .await;
        if reply.status != 401 {
            return reply;
        }
        self.token(company).await;
        self.server
            .http
            .read(path, Some(&self.tokens[company]))
            .await
    }

    /// The company reads. `received` is `None` for the read that carries the request.
    async fn read(&mut self, at: usize, received: Option<u64>) {
        let permission = &self.permissions[at];
        let query = match received {
            None => format!("request={}", permission.handle),
            Some(number) => format!("received={number}"),
        };
        let (company, path, sent) = (
            permission.company,
            format!("{}?{query}", permission.id),
            permission.sent,
        );
        let reply = self.read_as(company, &path).await;
        if reply.status != 200 {
            return;
        }
        self.played.tally("read");
        self.permissions[at].read = true;
        self.permissions[at].read_stored = true;
        if let Some(number) = received
            && (1..=sent as u64).contains(&number)
        {
            self.event(at, format!("received {number}"));
        }
        if let Some(version) = reply.body["answer"]["version"].as_u64() {
            let permission = &mut self.permissions[at];
            assert!(
                version as usize <= permission.versions.len(),
                "a read has a version that the books lack"
            );
            permission.sent = permission.sent.max(version as usize);
        }
        self.noticed().await;
    }

    /// The read that a company would make next, and now and then another.
    async fn some_read(&mut self, at: usize) {
        let permission = &self.permissions[at];
        let sent = permission.sent as u64;
        let connected = permission.read;
        let received = match self.dice.below(100) {
            _ if !connected && self.dice.chance(85) => None,
            0..74 => Some(sent),
            74..82 => Some(sent + 1 + self.dice.below(3)),
            82..90 => Some(self.dice.below(sent + 1)),
            90..94 => Some(u64::MAX),
            _ => None,
        };
        self.read(at, received).await;
    }

    async fn add_note(&mut self) {
        if self.notes.len() == MOST_NOTES {
            return;
        }
        let text = format!("I have tried dish {}.", self.notes.len() + 1);
        self.server
            .http
            .owner(Method::POST, "/owner/notes", json!({"text": text}))
            .await
            .expect(201);
        self.notes.push(text);
        self.held_notes.insert(self.notes.len() as i64);
        self.played.tally("note");
        self.noticed().await;
    }

    // ---- What the agent did by itself

    /// Lets the agent go on after something happened, and takes note if it begins to write. This comes right after the books
    /// have what happened, so that they say how much had happened when it began.
    async fn noticed(&mut self) {
        settle().await;
        self.notice();
    }

    /// Takes note of a write that has begun.
    fn notice(&mut self) {
        let Some(call) = self.model.0.lock().unwrap().waiting.take() else {
            return;
        };
        assert!(self.writing.is_none(), "the agent writes two texts at once");
        let company = usize::from(call.question == COMPANIES[1].question);
        let id = self.standing(company);
        let permission = self
            .permissions
            .iter()
            .position(|permission| permission.id == id)
            .unwrap();
        if call.notes != self.allowed(permission) {
            self.played.tally("a write with other notes than the books");
        }
        let began = self.permissions[permission].events.len();
        self.writing = Some(Writing {
            permission,
            began,
            row: self.last_row(),
            notes: call.notes,
            reply: call.reply,
        });
    }

    /// The model answers, and the agent does with the text what it does.
    async fn release(&mut self) {
        let Some(Writing {
            permission: at,
            began,
            row,
            notes,
            reply,
        }) = self.writing.take()
        else {
            return;
        };
        let kind = self.dice.below(100);
        if kind < 10 {
            let drafted = if kind < 5 {
                Err(PortFailure::Unreachable)
            } else {
                Ok(DraftOutput::File(Vec::new()))
            };
            self.played.tally(if kind < 5 {
                "a write that failed"
            } else {
                "a write with nothing to say"
            });
            let _ = reply.send(drafted);
            return settle().await;
        }
        let company = self.permissions[at].company;
        let current = self.permissions[at].versions.last().unwrap().clone();
        // A text that will wait is now and then the draft of an open page, so the person can refuse it and then say yes to it.
        let waits = self.permissions[at].mode != "unseen";
        let shown = self
            .page_of(company, |_| true)
            .filter(|_| waits && self.dice.chance(50));
        let shown = shown.and_then(|open| Some(self.open[open].page.as_ref()?.lines[0].0.clone()));
        let from_a_page = shown.is_some();
        let text = match self.dice.below(100) {
            _ if shown.is_some() => shown.unwrap(),
            0..6 => current.text.clone(),
            6..20 => {
                let known = self.known_texts(company);
                self.dice
                    .pick(&known)
                    .cloned()
                    .unwrap_or_else(|| current.text.clone())
            }
            20..25 => {
                let lines = self
                    .open
                    .iter()
                    .filter_map(|open| open.page.as_ref()?.lines.first());
                let lines: Vec<String> = lines.map(|(text, _)| text.clone()).collect();
                match self.dice.pick(&lines) {
                    Some(text) => text.clone(),
                    None => self.new_text(),
                }
            }
            _ => self.new_text(),
        };
        let given: Vec<i64> = notes.iter().copied().collect();
        let cited: BTreeSet<i64> = match self.dice.below(100) {
            0..10 => BTreeSet::new(),
            10..20 if current.cited.is_subset(&notes) => current.cited.clone(),
            _ => {
                let mut cited: BTreeSet<i64> = given.last().copied().into_iter().collect();
                cited.extend(self.dice.pick(&given));
                cited
            }
        };
        let judged = match self.dice.below(100) {
            0..72 => Judged::Clear,
            72..90 => Judged::Tells,
            _ => Judged::NoVerdict,
        };
        self.model.0.lock().unwrap().verdict = Some(judged);
        let _ = reply.send(Ok(sentences(vec![(text.clone(), cited.clone())])));
        settle().await;
        let asked = self.model.0.lock().unwrap().verdict.take().is_none();

        let id = self.permissions[at].id.clone();
        let next = self.permissions[at].versions.len() + 1;
        let took = self
            .version_of(&id)
            .is_some_and(|newest| newest.number == next && newest.author == "personalAgent");
        let held = self
            .history_since(row, &id, "held")
            .filter(|held| held["text"] == text.as_str());
        let held =
            held.map(|held| ["id", "reason"].map(|key| held[key].as_str().unwrap().to_owned()));
        // The Checker's answer counts where something was removed. A text that went out without it was not checked.
        let sure =
            self.permissions[at].removed.is_empty() || judged == Judged::Clear && (asked || !took);

        let from = self.number(notes);
        let says = self.number(self.allowed(at));
        let now = self.now();
        let draft = format!("{} {from} {began} {}", hexadecimal(&text), u8::from(sure));
        let permission = &self.permissions[at];
        let known = match &held {
            _ if took
                && permission
                    .events
                    .iter()
                    .any(|event| event.starts_with("restores")) =>
            {
                "it took effect after a restore"
            }
            _ if took => "",
            Some([_, reason]) => &format!("it was held back: {reason}"),
            None if !cited.is_empty() && cited == current.cited => {
                "it was held back: it cites the same notes as the current text"
            }
            None => "",
        };
        let answered = format!("{}\t{known}", if took { "yes" } else { "no" });
        let (mode, lasts, events) = (
            permission.mode,
            permission.lasts,
            permission.events.join(" "),
        );
        let case = format!("changing {mode} {lasts} {says} {now} {draft} {events}");
        self.played.case(case.trim_end(), answered.trim_end());
        self.played.tally(if took {
            "a text took effect"
        } else {
            "a text did not take effect"
        });

        if took {
            self.event(at, format!("own {draft} {now}"));
            let permission = &mut self.permissions[at];
            permission.versions.push(Written { text, from, cited });
            permission.stored = permission.versions.len();
            permission.at = now;
        } else if let Some([held, reason]) = held {
            // The program says nothing about when the agent may ask. So the player checks here whether a refusal holds
            // the text back (rule 10).
            let held_back = self.topics[company]
                .still_refused()
                .any(|refusal| refusal.text == text || refusal.from == says);
            assert!(!held_back, "the agent asks in spite of a refusal");
            self.held.insert((held, text.clone()), from);
            if ["unsure", "typed", "withoutNote"].contains(&reason.as_str()) {
                self.event(at, format!("unsure {} {from}", hexadecimal(&text)));
            }
            self.open_permission(at).await;
            // The person often decides at once about words that they have just seen on a page.
            if from_a_page && self.dice.chance(70) {
                self.press(at).await;
            }
        }
    }

    // ---- The clock and restores

    /// Often to a time that decides something, or one millisecond to either side of it.
    async fn move_clock(&mut self, at: Option<usize>) {
        let now = self.now();
        let mut times: Vec<i64> = Vec::new();
        if let Some(permission) = at.map(|at| &self.permissions[at]) {
            times.push(permission.at + permission.lasts);
        }
        if self.dice.chance(15) {
            times = self
                .permissions
                .iter()
                .filter(|permission| !permission.read)
                .map(|one| one.decide_by)
                .collect();
            times.extend(self.open.iter().map(|open| open.decide_by));
        }
        times.retain(|time| *time + 1 > now);
        let by = match self.dice.pick(&times) {
            Some(time) if self.dice.chance(75) => time - 1 + self.dice.below(3) as i64 - now,
            _ => *self
                .dice
                .pick(&[1, 999, 1000, 1001, 59_999, 60_000, 10 * MINUTE])
                .unwrap(),
        };
        self.advance(by.max(0)).await;
    }

    async fn advance(&mut self, by: i64) {
        self.server.clock.advance(TimeDelta::milliseconds(by));
        settle().await;
        let now = self.now();
        self.open.retain(|open| now < open.decide_by);
        // Rule 2
        for at in 0..self.permissions.len() {
            let permission = &self.permissions[at];
            if !permission.read && !permission.ended && now >= permission.decide_by {
                self.ends(at);
            }
        }
        if self.browser.needs_sign_in(&self.server) {
            for permission in &mut self.permissions {
                permission.seen.clear(); // The agent doesn't take a form from an older session.
            }
        }
        self.noticed().await;
    }

    fn back_up(&mut self) {
        let backup = Backup {
            store: self.server.copy_store(),
            notes: self.held_notes.clone(),
            stored: self
                .permissions
                .iter()
                .map(|one| (one.stored, one.read_stored))
                .collect(),
        };
        if self.backups.len() < 4 {
            self.backups.push(backup);
        } else {
            let at = self.dice.below(4) as usize;
            self.backups[at] = backup;
        }
    }

    /// Puts an older copy of the store back. A write that is under way is lost with the agent.
    async fn restore(&mut self) {
        let index = self.dice.below(self.backups.len() as u64) as usize;
        if self.writing.take().is_some() {
            self.played.tally("a write cut off by a restore");
        }
        let store = self.backups[index].store.clone();
        self.server
            .restore_with(&store, self.model.clone(), Some(self.model.clone()))
            .await;
        self.model.0.lock().unwrap().waiting = None;
        self.held_notes = self.backups[index].notes.clone();
        self.open.clear(); // The person closes the pages that they had open.
        self.browser = Browser::default(); // The copy need not have the session.
        self.played.tally("restore");
        for at in 0..self.permissions.len() {
            let copy = self.backups[index].stored.get(at);
            let (stored, read_stored) = copy.copied().unwrap_or_default();
            let permission = &mut self.permissions[at];
            permission.stored = stored;
            permission.read_stored = read_stored;
            permission.seen.clear();
            let has = stored == permission.versions.len();
            self.event(at, format!("restores {}", u8::from(has)));
        }
        self.noticed().await;
        for company in 0..COMPANIES.len() {
            if let Some(at) = self.newest_of(company)
                && self.version_of(&self.permissions[at].id).is_some()
            {
                self.open_permission(at).await;
            }
        }
    }

    /// The store has the versions that the books say, so nothing took effect unseen.
    fn check_books(&self) {
        for permission in &self.permissions {
            if let Some(newest) = self.version_of(&permission.id) {
                let text = permission.last_stored().map(|last| &last.text);
                assert_eq!(
                    (newest.number, Some(&newest.text)),
                    (permission.stored, text),
                    "the store and the books differ for {:?}",
                    permission.events
                );
            }
        }
    }

    // ---- A history

    /// A permission, mostly the newest one for a question.
    fn some_permission(&mut self) -> Option<usize> {
        let company = self.dice.below(2) as usize;
        match self.newest_of(company) {
            Some(at) if self.dice.chance(85) => Some(at),
            _ if self.permissions.is_empty() => None,
            _ => Some(self.dice.below(self.permissions.len() as u64) as usize),
        }
    }

    fn some_open(&mut self) -> Option<usize> {
        if self.open.is_empty() {
            None
        } else {
            Some(self.dice.below(self.open.len() as u64) as usize)
        }
    }

    /// What it takes for the agent to write: the current text arrives, a note comes, and the text is due.
    async fn carry_on(&mut self, at: usize, note: u64) {
        let sent = self.permissions[at].sent as u64;
        let first = !self.permissions[at].read;
        self.read(at, if first { None } else { Some(sent) }).await;
        let sent = self.permissions[at].sent as u64;
        self.read(at, Some(sent)).await;
        if self.dice.chance(note) {
            self.add_note().await;
        }
        if self.dice.chance(85) {
            let due = self.permissions[at].at + self.permissions[at].lasts;
            let by = due - self.now() - 1 + self.dice.below(3) as i64;
            self.advance(by.max(0)).await;
        }
    }

    /// The person decides something while the agent writes, and all goes on as if the agent were not writing.
    async fn overtake(&mut self) {
        let Some(at) = self.writing.as_ref().map(|writing| writing.permission) else {
            return;
        };
        match self.dice.below(10) {
            0..6 => self.revise(at).await,
            6 => self.set_aside(at).await,
            7 => self.stop(at).await,
            _ => {
                if let Some(open) = self.some_open() {
                    self.share_page(open).await;
                }
            }
        }
        let company = self.permissions[at].company;
        let at = self.newest_of(company).unwrap();
        if self.dice.chance(80) {
            self.carry_on(at, 90).await;
        }
    }

    async fn step(&mut self) {
        if self.writing.is_some() {
            match self.dice.below(100) {
                0..55 => self.release().await,
                55..65 => self.overtake().await,
                _ => self.act().await,
            }
        } else {
            self.act().await;
        }
        self.noticed().await;
        self.check_books();
    }

    async fn act(&mut self) {
        let free = self.free();
        let at = self.some_permission();
        let open = self.some_open();
        let company = self.dice.below(2) as usize;
        match (self.dice.below(100), at, open) {
            (0..8, ..) => self.ask(company).await,
            (8..17, _, Some(open)) => {
                let stale = self.open[open].page.as_ref().is_none_or(|page| page.stale);
                if stale && free {
                    self.look(open).await;
                } else if !stale {
                    self.share_page(open).await;
                }
            }
            (17, _, Some(open)) => self.share_typed(open).await,
            (18..21, _, Some(open)) if free => self.redraft(open).await,
            (21..48, Some(at), _) => self.carry_on(at, 90).await,
            (48..57, Some(at), _) => self.some_read(at).await,
            (57..60, ..) => self.add_note().await,
            (60..68, ..) => self.move_clock(at).await,
            (68..70, Some(at), _) => self.revise(at).await,
            (70, Some(at), _) => self.set_aside(at).await,
            (71, Some(at), _) => self.stop(at).await,
            (72..86, Some(at), _) => self.press(at).await,
            (86..92, Some(at), _) if self.version_of(&self.permissions[at].id).is_some() => {
                self.open_permission(at).await
            }
            (92..99, ..) => self.back_up(),
            (99, ..) if self.dice.chance(60) => self.restore().await,
            _ => self.ask(company).await,
        }
    }
}

async fn history(seed: u64) -> Played {
    let mut play = Play::start(seed).await;
    for company in 0..COMPANIES.len() {
        play.ask(company).await;
        play.share_page(play.open.len() - 1).await;
    }
    for _ in 0..120 {
        play.step().await;
    }
    play.server.stop().await;
    play.played
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    player::play(history).await;
}
