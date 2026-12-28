//! Plays random histories on the whole public personal agent, and writes down what each read returned. A read gives a case for
//! `reading`, with what the store and the record had just before it. If a copy of the store came back before, the read can give
//! another one, with what that copy had. It also gives a case for `keeping`. That one has only what happened until then: what
//! the person did, which texts of its own the agent let take effect, whether the company had read the permission with its
//! request, when the agent was cut off, and when the store was copied and a copy came back. agents.py puts the path of the
//! checkout in and compiles this.
//!
//! The store and the record are read from the agent's two SQLite files. All times are in milliseconds. The agent never
//! unlocks its record, so the player reads a copy of that file. The player runs on one thread, so the agent does nothing while
//! the player looks.

mod browser;
mod player;
#[path = "CHECKOUT/implementations/personal-agent/tests/recorder/support/mod.rs"]
#[allow(dead_code)]
mod support;

use browser::{Browser, draft_in, filled_form};
use chrono::{DateTime, TimeDelta, Utc};
use openangel_agent::ports::{Clock, DraftFuture, DraftNote, DraftOutput, Drafter};
use player::{Dice, Played, hexadecimal, settle};
use reqwest::Method;
use rusqlite::{Connection, OpenFlags, types::ValueRef};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    fmt::Write as _,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};
use support::*;

/// Writes a new text whenever the agent asks for one, and keeps them all. Each has the signs that a page has to escape.
#[derive(Default)]
struct Writer(Mutex<Vec<String>>);

impl Drafter for Writer {
    fn draft<'a>(&'a self, _: &'a str, _: &'a str, _: &'a [DraftNote]) -> DraftFuture<'a> {
        let mut written = self.0.lock().unwrap();
        let text = format!("I'd like \"<fish> & chips\", dish {}.", written.len() + 1);
        written.push(text.clone());
        Box::pin(async { Ok(DraftOutput::File(vec![text])) })
    }
}

// ---- What the two files have, in the words of a case

fn word(value: ValueRef<'_>) -> String {
    match value {
        ValueRef::Null => "-".into(),
        ValueRef::Integer(number) => number.to_string(),
        ValueRef::Text(text) => hexadecimal(text),
        other => panic!("{other:?}"),
    }
}

/// The rows of a query, each as the words of a case: how many there are, and then all of them.
fn rows(file: &Connection, columns: usize, query: &str) -> String {
    let mut query = file.prepare(query).unwrap();
    let rows: Vec<String> = query
        .query_map([], |row| {
            let words: Vec<String> = (0..columns)
                .map(|at| word(row.get_ref(at).unwrap()))
                .collect();
            Ok(words.join(" "))
        })
        .unwrap()
        .map(|row| row.unwrap())
        .collect();
    let mut words = vec![rows.len().to_string()];
    words.extend(rows);
    words.join(" ")
}

struct Rows {
    change: i64,
    rows: String,
}

fn open(path: &Path) -> Connection {
    let file = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    file.busy_timeout(Duration::from_secs(10)).unwrap();
    file
}

fn store_rows(path: &Path) -> Rows {
    let mut file = open(path);
    let file = file.transaction().unwrap();
    Rows {
        change: file.query_row("SELECT change FROM known_record", [], |row| row.get(0)).unwrap(),
        rows: rows(
            &file,
            9,
            "SELECT p.id, r.client_id, r.id, iif(p.connection IS NULL, 0, 1), r.decide_by, p.ask_by,
                    r.stop_within_seconds * 1000, v.text, v.version
             FROM permissions p JOIN requests r ON r.id = p.request_id
             JOIN answer_versions v ON v.permission_id = p.id
                  AND v.version = (SELECT MAX(version) FROM answer_versions WHERE permission_id = p.id)
             ORDER BY p.rowid",
        ),
    }
}

fn with_record<T>(path: &Path, look: impl Fn(&Connection) -> T) -> T {
    let scratch = scratch();
    let copy = scratch.path().join("record.sqlite");
    std::fs::copy(path, &copy).unwrap();
    look(&open(&copy))
}

fn record_rows(path: &Path) -> Rows {
    with_record(path, |file| Rows {
        change: file
            .query_row("SELECT change FROM about", [], |row| row.get(0))
            .unwrap(),
        rows: rows(
            file,
            4,
            "SELECT id, revoked_at, iif(aside_at IS NULL, 0, 1), highest_version FROM permissions ORDER BY rowid",
        ),
    })
}

// ---- A history

struct Request {
    company: usize,
    /// Whose question it is. A company can also ask the other one's.
    question: usize,
    handle: String,
    lasts: i64,
    stop_within: i64,
    decide_by: i64,
}

struct Given {
    company: usize,
    question: usize,
    handle: String,
    id: String,
    /// The version that the company got last
    sent: u64,
}

/// What the person can do with a permission.
#[derive(Clone, Copy, Debug)]
enum Act {
    Text,
    SetAside,
    Stop,
}

/// What a read says.
#[derive(PartialEq)]
enum Says {
    /// The request, as in the read that a company makes as soon as the person said yes
    Request,
    /// The version that the company got last
    Received,
    /// Often one of these two, and now and then for a permission that is not there, or with the token of the other company
    Anything,
}

/// A copy of the store that came back.
struct Returned {
    store: Rows,
    /// The last change that the record had then
    change: i64,
}

/// Something that happened, in the words of a case for `keeping`. A copy of the store, and one that comes back, are about all
/// permissions.
struct Happened {
    about: Option<String>,
    words: String,
}

struct Play {
    server: Server,
    writer: Arc<Writer>,
    browser: Browser,
    dice: Dice,
    secrets: Vec<String>,
    tokens: Vec<String>,
    open: Vec<Request>,
    given: Vec<Given>,
    copies: Vec<Vec<u8>>,
    happened: Vec<Happened>,
    /// The permission and the number of each version that the agent let take effect by itself
    own: HashSet<(String, i64)>,
    /// How many texts the writer had written when the player last looked
    written: usize,
    /// The store refuses to save.
    refuses: bool,
    texts: u64,
    played: Played,
}

const COMPANIES: [Fixture; 2] = [BENTO, TIFFIN];

impl Play {
    async fn start(seed: u64) -> Self {
        let writer = Arc::new(Writer::default());
        let server =
            Server::start_without_notes(writer.clone(), None, Duration::from_secs(5), true).await;
        let mut secrets = Vec::new();
        for company in &COMPANIES {
            secrets.push(company.register(&server.http).await);
        }
        let mut play = Self {
            server,
            writer,
            browser: Browser::default(),
            dice: Dice(seed),
            secrets,
            tokens: vec![String::new(); COMPANIES.len()],
            open: Vec::new(),
            given: Vec::new(),
            copies: Vec::new(),
            happened: Vec::new(),
            own: HashSet::new(),
            written: 0,
            refuses: false,
            texts: 0,
            played: Played::default(),
        };
        play.add_note().await; // Without a note the agent has no draft for a decision page.
        play.back_up(); // from before the first request
        play
    }

    fn now(&self) -> i64 {
        self.server.clock.now().timestamp_millis()
    }

    async fn token(&mut self, company: usize) {
        let reply = self
            .server
            .http
            .token(COMPANIES[company].id, &self.secrets[company])
            .await;
        self.tokens[company] = field(&reply.expect(200).body, "access_token");
    }

    fn text(&mut self) -> String {
        self.texts += 1;
        let base = *self
            .dice
            .pick(&[
                "I like soup",
                "Eu gosto de pão",
                "麺が好き",
                "Curry 🍛, please",
            ])
            .unwrap();
        // The same words can come back in a later version.
        if self.dice.below(4) == 0 {
            base.into()
        } else {
            format!("{base} {}.", self.texts)
        }
    }

    fn happens(&mut self, about: &str, words: String) {
        self.happened.push(Happened {
            about: Some(about.into()),
            words,
        });
    }

    /// Lets the agent go on after something that can make it write by itself, and puts the texts that took effect into the
    /// books. This returns the id of a permission with such a text.
    async fn goes_on(&mut self) -> Option<String> {
        settle().await;
        let new = self.writer.0.lock().unwrap()[self.written..].to_vec();
        self.written += new.len();
        let store = open(&self.server.store_path());
        let mut query = store
            .prepare(
                "SELECT permission_id, version, text FROM answer_versions WHERE author = 'personalAgent' ORDER BY rowid",
            )
            .unwrap();
        let own: Vec<(String, i64, String)> = query
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .map(|row| row.unwrap())
            .collect();
        let mut changed = None;
        for (id, version, text) in own {
            if self.own.insert((id.clone(), version)) {
                // By itself, this agent lets a text take effect only right after it wrote it. An older one could undo what
                // the person did since.
                assert!(new.contains(&text), "took effect, but isn't new: {text}");
                self.happens(&id, format!("saved text {}", hexadecimal(text)));
                self.played.tally("a text of the agent's own took effect");
                changed = Some(id);
            }
        }
        changed
    }

    async fn advance(&mut self, by: i64) -> Option<String> {
        self.server.clock.advance(TimeDelta::milliseconds(by));
        self.goes_on().await
    }

    /// What happened so far, for the permission with this id. Of another one it only says that something changed.
    fn history_of(&self, id: &str) -> String {
        let mut history = String::new();
        for Happened { about, words } in &self.happened {
            if about.as_ref().is_none_or(|about| about == id) {
                write!(history, " {words}").unwrap();
            } else if let Some((how, _)) = words.split_once(' ') {
                write!(history, " {how} other").unwrap();
            }
        }
        history
    }

    async fn step(&mut self) {
        let changed = match self.dice.below(100) {
            0..8 => return self.ask().await,
            8..16 => return self.decide().await,
            16..26 => self.act(Act::Text).await,
            26..30 => self.act(Act::SetAside).await,
            30..33 => self.act(Act::Stop).await,
            33..38 => self.press().await,
            38..48 => self.cut_off().await,
            48..54 => self.move_clock().await,
            54..60 => self.an_hour().await,
            60..68 => {
                self.back_up();
                return;
            }
            68..73 => return self.restore().await,
            _ => self.one_of_them(),
        };
        // So the company often reads a permission right after it changed.
        if changed.is_some() || self.dice.below(8) == 0 {
            self.read(changed, None, Says::Anything).await;
        }
    }

    fn ids(&self, query: &str) -> Vec<String> {
        let store = open(&self.server.store_path());
        let mut query = store.prepare(query).unwrap();
        let ids = query.query_map([], |row| row.get(0)).unwrap();
        ids.map(|id| id.unwrap()).collect()
    }

    /// A permission, mostly one that the store still has.
    fn one_of_them(&mut self) -> Option<String> {
        let there = self.ids("SELECT id FROM permissions ORDER BY rowid");
        if there.is_empty() || self.dice.below(6) == 0 {
            return self.dice.pick(&self.given).map(|given| given.id.clone());
        }
        self.dice.pick(&there).cloned()
    }

    async fn ask(&mut self) {
        let company = self.dice.below(2) as usize;
        let question = self.dice.below(8).min(1) as usize ^ company ^ 1;
        let lasts = *self.dice.pick(&[1, 60, 3600]).unwrap();
        let stop_within = *self.dice.pick(&[1, 10, 60, 86_400, 2_592_000]).unwrap();
        if let Some(request) = self.request(company, question, lasts, stop_within).await {
            self.open.push(request);
        }
    }

    async fn request(
        &mut self,
        company: usize,
        question: usize,
        lasts: i64,
        stop_within: i64,
    ) -> Option<Request> {
        let body = COMPANIES[question].ask_body(Terms::new(lasts, stop_within));
        for _ in 0..2 {
            let reply = self
                .server
                .http
                .ask(Some(&self.tokens[company]), body.clone())
                .await;
            match reply.status {
                201 => {
                    let handle = field(&reply.body, "request");
                    let decide_by = time(&reply.body["decideBy"]).timestamp_millis();
                    return Some(Request {
                        company,
                        question,
                        handle,
                        lasts,
                        stop_within,
                        decide_by,
                    });
                }
                401 => self.token(company).await,
                429 => return None,
                other => panic!("a request got {other}"),
            }
        }
        panic!("a new token was refused");
    }

    /// The person says yes to words of their own. This returns the id of the permission, unless the agent doesn't count the
    /// yes.
    async fn share(&mut self, request: Request, mode: Sharing) -> Option<String> {
        let text = self.text();
        let body = json!({"decision": "share", "text": text, "mode": mode});
        let reply = self.server.http.decide(&request.handle, body).await;
        let (how, id) = match reply.status {
            200 => ("saved", permission_from(&destination(reply))),
            500 if self.refuses => ("cutOff", self.id_in_record(&request.handle)),
            404 => return None,
            other => panic!("a yes got {other}"),
        };
        let once = matches!(mode, Sharing::ShareOnce);
        self.shared(request, how, &id, once, &text);
        Some(id)
    }

    /// The person says yes to the agent's draft on the decision page, and lets the agent send later ones unseen.
    async fn share_draft(&mut self, request: Request) -> Option<String> {
        let path = format!("/openangel/connect/{}", request.handle);
        let page = self
            .browser
            .visit(&self.server, Method::GET, &path, None)
            .await;
        if page.status == 404 {
            return None;
        }
        let draft = draft_in(&page.markup);
        assert_eq!(draft.len(), 1, "the writer gives one sentence");
        let chosen = [("decision", "share"), ("mode", "current"), ("keep", "0")];
        let chosen = chosen.map(|(name, value)| (name, value.to_owned()));
        let form = filled_form(&page.markup, &path, &chosen);
        let yes = self
            .browser
            .visit(&self.server, Method::POST, &path, Some(form))
            .await;
        let (_, id) = yes.refresh.split_once("permission=").unwrap();
        self.shared(request, "saved", id, false, &draft[0]);
        self.played.tally("a yes to a draft");
        Some(id.to_owned())
    }

    /// What a yes does to the books.
    fn shared(&mut self, request: Request, how: &str, id: &str, once: bool, text: &str) {
        let now = self.now();
        let Request {
            company,
            question,
            handle,
            lasts,
            stop_within,
            decide_by,
        } = request;
        // A yes ends the older permissions for the same question.
        let older = self
            .given
            .iter()
            .filter(|given| (given.company, given.question) == (company, question));
        for id in older.map(|given| given.id.clone()).collect::<Vec<_>>() {
            self.happens(&id, format!("{how} stop {now}"));
        }
        let ask_by = if once {
            (now + lasts * 1000).to_string()
        } else {
            "-".into()
        };
        let whose = hexadecimal(COMPANIES[company].id);
        let (from, text) = (hexadecimal(&handle), hexadecimal(text));
        self.happens(
            id,
            format!(
                "{how} share {whose} {from} {decide_by} {ask_by} {} {text}",
                stop_within * 1000
            ),
        );
        self.given.push(Given {
            company,
            question,
            handle,
            id: id.into(),
            sent: 0,
        });
        self.played.tally(format!("{how} a yes"));
    }

    fn id_in_record(&self, handle: &str) -> String {
        with_record(&self.server.data.path().join("record.sqlite"), |file| {
            let query = "SELECT permission_id FROM decisions WHERE request_id = ?1";
            file.query_row(query, [handle], |row| row.get(0)).unwrap()
        })
    }

    async fn decide(&mut self) {
        if self.open.is_empty() {
            return;
        }
        let at = self.dice.below(self.open.len() as u64) as usize;
        let request = self.open.swap_remove(at);
        if self.dice.below(8) == 0 {
            self.server
                .http
                .decide(&request.handle, json!({"decision": "doNotShare"}))
                .await;
            return;
        }
        let id = match self.dice.below(6) {
            0 => self.share(request, Sharing::ShareOnce).await,
            1 => self.share(request, Sharing::KeepCurrent).await,
            2 => self.share(request, Sharing::KeepCurrentUnseen).await,
            _ => self.share_draft(request).await,
        };
        if let Some(id) = id
            && self.dice.below(4) > 0
        {
            self.read(Some(id), None, Says::Request).await;
        }
    }

    /// The person does something with a permission. This returns its id.
    async fn act(&mut self, act: Act) -> Option<String> {
        let id = self.one_of_them()?;
        let (method, path, body, words) = match act {
            Act::Text => {
                let text = self.text();
                (
                    Method::POST,
                    "answers",
                    json!({"text": text}),
                    format!("text {}", hexadecimal(text)),
                )
            }
            Act::SetAside => (Method::DELETE, "answers", Value::Null, "aside".into()),
            Act::Stop => (
                Method::DELETE,
                "permissions",
                Value::Null,
                format!("stop {}", self.now()),
            ),
        };
        let reply = self
            .server
            .http
            .owner(method, &format!("/owner/{path}/{id}"), body)
            .await;
        let how = match reply.status {
            200 | 204 => "saved",
            500 if self.refuses => "cutOff",
            // These count whatever the agent answers, also for a permission that the store has lost (rule 15).
            404 if matches!(act, Act::Stop) => "saved",
            404 | 409 if !matches!(act, Act::Text) && self.newest_like(&id).is_none() => "saved",
            404 | 409 => return Some(id),
            other => panic!("{act:?} got {other}"),
        };
        self.happens(&id, format!("{how} {words}"));
        if let (Act::Stop, Some(newest)) = (act, self.newest_like(&id)) {
            // If the store has lost the newest permission for the same question, the agent ends that one.
            self.happens(&newest, format!("{how} {words}"));
        }
        self.played.tally(format!("{how} {act:?}"));
        Some(id)
    }

    /// The person opens the page of a permission, and presses a button beside the text that waits there. This returns its id.
    async fn press(&mut self) -> Option<String> {
        let held = self.ids("SELECT permission_id FROM held_texts ORDER BY rowid");
        let id = self.dice.pick(&held)?.clone();
        let waiting = self.browser.waiting(&self.server, &id).await;
        let waiting = waiting.expect("the page doesn't have the text that waits");
        let button = if self.dice.below(4) > 0 {
            "send"
        } else {
            waiting.no
        };
        let reply = self.browser.press(&self.server, &waiting, button).await;
        assert_eq!(reply.status, 303, "{button} did not count");
        match button {
            "send" => self.happens(&id, format!("saved text {}", hexadecimal(&waiting.text))),
            "aside" => self.happens(&id, "saved aside".into()),
            _ => {} // A refused text changes nothing for a read.
        }
        self.played
            .tally(format!("{button} beside a text that waits"));
        Some(id)
    }

    /// The newest permission for the same question, if it is another one.
    fn newest_like(&self, id: &str) -> Option<String> {
        let asked = |given: &Given| (given.company, given.question);
        let this = self.given.iter().find(|given| given.id == id)?;
        let newest = self
            .given
            .iter()
            .rfind(|given| asked(given) == asked(this))?;
        (newest.id != id).then(|| newest.id.clone())
    }

    async fn add_note(&mut self) {
        let text = self.text();
        self.server
            .http
            .owner(Method::POST, "/owner/notes", json!({"text": text}))
            .await
            .expect(201);
    }

    /// What it takes for the agent to write by itself: the company gets the newest text and says so, a note comes, and the
    /// period of that text is over.
    async fn an_hour(&mut self) -> Option<String> {
        for at in 0..self.given.len() {
            if self.dice.below(3) > 0 {
                let Given { id, sent, .. } = &self.given[at];
                let (id, new) = (id.clone(), *sent == 0);
                let first = if new { Says::Request } else { Says::Received };
                self.read(Some(id.clone()), None, first).await;
                self.read(Some(id), None, Says::Received).await;
            }
        }
        self.add_note().await;
        self.advance(3_601_000).await
    }

    /// Often to a time that decides something, or one millisecond to either side of it.
    async fn move_clock(&mut self) -> Option<String> {
        let now = self.now();
        let file = open(&self.server.store_path());
        let mut query = file
            .prepare("SELECT decide_by FROM requests UNION SELECT ask_by FROM permissions WHERE ask_by IS NOT NULL")
            .unwrap();
        let times = query
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(|at| at.unwrap());
        let times: Vec<i64> = times.filter(|at| *at + 1 > now).collect();
        let by = match self.dice.pick(&times) {
            Some(at) if self.dice.below(2) == 0 => at - 1 + self.dice.below(3) as i64 - now,
            _ => *self
                .dice
                .pick(&[1, 999, 1000, 10_000, 59_999, 60_000, 600_000])
                .unwrap(),
        };
        self.advance(by.max(0)).await
    }

    /// The person decides something, and the agent is cut off after it saved the record and before it saved the store. This
    /// returns the id of the permission.
    async fn cut_off(&mut self) -> Option<String> {
        // The agent can end if a commit of its own fails, so what the last step left to do comes first.
        settle().await;
        self.server.stop_saving();
        self.refuses = true;
        let id = match (self.dice.below(8), self.open.pop()) {
            (0, Some(request)) => self.share(request, Sharing::KeepCurrent).await,
            (which, request) => {
                self.open.extend(request);
                self.act([Act::Text, Act::Text, Act::SetAside, Act::Stop][which as usize % 4])
                    .await
            }
        };
        self.refuses = false;
        self.server.save_again();
        id
    }

    /// Copies the store, and returns the number of the copy.
    fn back_up(&mut self) -> usize {
        let place = self.copies.len();
        self.copies.push(self.server.copy_store());
        self.happened.push(Happened {
            about: None,
            words: format!("backup {place}"),
        });
        place
    }

    /// Puts an older copy of the store back, and returns what that copy has.
    async fn put_back(&mut self, place: usize) -> Returned {
        let copy = &self.copies[place];
        let scratch = scratch();
        let path = scratch.path().join("copy.sqlite");
        std::fs::write(&path, copy).unwrap();
        let returned = Returned {
            store: store_rows(&path),
            change: record_rows(&self.server.data.path().join("record.sqlite")).change,
        };
        self.server
            .restore_with(copy, self.writer.clone(), None)
            .await;
        self.browser = Browser::default(); // The copy need not have the session.
        self.happened.push(Happened {
            about: None,
            words: format!("restore {place}"),
        });
        self.played.tally("restore");
        self.goes_on().await;
        returned
    }

    /// The store loses a permission that the person shared once, and a newer yes to the same question ends it in the
    /// record. That yes comes about when `askBy` comes, since a stop only counts before it. Then the store gets the
    /// permission back.
    async fn lost_and_found(&mut self) {
        let company = self.dice.below(2) as usize;
        let Some(request) = self.request(company, company, 60, 600).await else {
            return;
        };
        let Some(id) = self.share(request, Sharing::ShareOnce).await else {
            return;
        };
        let ask_by = self.now() + 60_000;
        self.read(Some(id.clone()), None, Says::Request).await;
        let with_it = self.back_up();

        self.put_back(0).await;
        let stop = ask_by + *self.dice.pick(&[-20_000, -1, 0, 1, 20_000]).unwrap();
        self.advance(stop - self.now()).await;
        let Some(request) = self.request(company, company, 60, 600).await else {
            return;
        };
        let Some(_) = self.share(request, Sharing::KeepCurrent).await else {
            return;
        };

        let old = self.put_back(with_it).await;
        let name = if stop < ask_by {
            "stop before askBy"
        } else {
            "stop from askBy on"
        };
        for wait in [0, 10_000, 60_000] {
            self.advance(wait).await;
            self.read(Some(id.clone()), Some(&old), Says::Request).await;
            self.played.tally(name);
        }
    }

    /// Puts an older copy of the store back. Then one read of each permission, which the copy itself also has to explain.
    async fn restore(&mut self) {
        let place = self.dice.below(self.copies.len() as u64) as usize;
        let old = self.put_back(place).await;
        let ids: Vec<String> = self.given.iter().map(|given| given.id.clone()).collect();
        for id in ids {
            self.read(Some(id), Some(&old), Says::Anything).await;
        }
    }

    async fn read(&mut self, id: Option<String>, copy: Option<&Returned>, says: Says) {
        let anything = says == Says::Anything;
        let id = match id {
            Some(id) if !anything || self.dice.below(40) > 0 => id,
            _ => "p_not-this-one".into(),
        };
        let given = self.given.iter().find(|given| given.id == id);
        let (mut company, handle, sent) = given.map_or((0, "r_not-this-one", 0), |given| {
            (given.company, given.handle.as_str(), given.sent)
        });
        if anything && self.dice.below(12) == 0 {
            company = 1 - company;
        }
        let other = self
            .dice
            .pick(&self.given)
            .map_or("r_not-this-one", |given| given.handle.as_str());
        let (query, words) = match (says, self.dice.below(20)) {
            (Says::Request, _) | (Says::Anything, 0..6) => (
                format!("?request={handle}"),
                format!("request {}", hexadecimal(handle)),
            ),
            (Says::Received, _) | (_, 6..11) => {
                (format!("?received={sent}"), format!("received {sent}"))
            }
            (_, 11..13) => (
                format!("?request={other}"),
                format!("request {}", hexadecimal(other)),
            ),
            (_, 13) => {
                // The program has one case for all of these: the read says neither which request it is for nor what arrived.
                let wrong = [
                    "",
                    "?",
                    "?received=",
                    "?received=one",
                    "?received=-1",
                    "?received=1.0",
                    "?request=",
                    "?version=1",
                ];
                ((*self.dice.pick(&wrong).unwrap()).into(), "neither".into())
            }
            (_, 14) => (
                "?received=18446744073709551615".into(),
                "received 18446744073709551615".into(),
            ),
            _ => {
                let received = self.dice.below(6);
                (
                    format!("?received={received}"),
                    format!("received {received}"),
                )
            }
        };
        let path = format!("{id}{query}");
        let record = self.server.data.path().join("record.sqlite");
        for _ in 0..2 {
            let store = store_rows(&self.server.store_path());
            let before = record_rows(&record);
            let now = self.now();
            let reply = self
                .server
                .http
                .read(&path, Some(&self.tokens[company]))
                .await;
            if reply.status == 401 {
                self.token(company).await;
                continue;
            }
            let history = self.history_of(&id);
            if reply.status == 200 && words.starts_with("request") {
                self.happens(&id, "connected".into());
            }
            if let Some(version) = reply.body["answer"]["version"].as_u64() {
                let mut given = self.given.iter_mut();
                given.find(|given| given.id == id).unwrap().sent = version;
            }
            let whose = hexadecimal(COMPANIES[company].id);
            let answered = answer(&reply);
            self.played.case(
                &format!("keeping {now} {whose} {words}{history}"),
                &answered,
            );
            // The copy also explains the reply, unless the agent has let a text take effect since.
            let copy = copy.filter(|copy| copy.change == before.change);
            for store in [Some(&store), copy.map(|copy| &copy.store)]
                .into_iter()
                .flatten()
            {
                let changes = format!("{} {}", store.change, before.change);
                let id = hexadecimal(&id);
                let case = format!(
                    "reading {now} {id} {whose} {words} {changes} {} {}",
                    store.rows, before.rows
                );
                self.played.case(&case, &answered);
            }
            self.played.tally(if copy.is_some() {
                "read after a restore"
            } else {
                "read"
            });
            self.goes_on().await;
            return;
        }
        panic!("a new token was refused");
    }
}

fn answer(reply: &Exchange) -> String {
    match reply.status {
        200 => {}
        404 => return "unknown".into(),
        500..600 => return "trouble".into(),
        other => panic!("a read got {other}"),
    }
    match (
        reply.body["status"].as_str().unwrap(),
        &reply.body["answer"],
    ) {
        ("active", Value::Null) => "empty".into(),
        ("active", answer) => {
            let use_by: DateTime<Utc> = time(&answer["useBy"]);
            let text = hexadecimal(answer["text"].as_str().unwrap());
            format!(
                "active {text} {} {}",
                answer["version"],
                use_by.timestamp_millis()
            )
        }
        (over @ ("revoked" | "expired"), Value::Null) => over.into(),
        other => panic!("{other:?}"),
    }
}

async fn history(seed: u64) -> Played {
    let mut play = Play::start(seed).await;
    for _ in 0..3 {
        play.ask().await;
        play.decide().await;
        play.an_hour().await;
    }
    for _ in 0..60 {
        play.step().await;
    }
    for _ in 0..3 {
        play.lost_and_found().await;
    }
    play.server.stop().await;
    play.played
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    player::play(history).await;
}
