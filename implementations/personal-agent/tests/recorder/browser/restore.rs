//! Rule 15: an older copy of the store comes back, and nothing that the person ended comes with it.

use chrono::{DateTime, TimeDelta, Utc};
use openangel_agent::ports::Clock;
use serde_json::{Value, json};

use super::{pages::record, *};

const NEWER: &str = "I like lentil soup.";
const LOST: &str = "Your agent lost your newest text.";

/// Bento keeps version 1, and the copy of the store is from that moment.
struct Copied {
    visit: Visit,
    token: String,
    id: String,
    before_sharing: Vec<u8>,
    copy: Vec<u8>,
}

impl Copied {
    async fn start(mode: Sharing) -> Self {
        let visit = Visit::sign_in(Server::start().await).await;
        let http = visit.http();
        let token = BENTO.token(http).await;
        let before_sharing = visit.server.copy_store();
        let terms = Terms::new(600, 60);
        let id = BENTO.connect(http, &token, terms, mode).await.id;
        http.read_received(&id, &token, 1).await.expect(200);
        let copy = visit.server.copy_store();
        visit.server.clock.advance(TimeDelta::minutes(1));
        Self {
            visit,
            token,
            id,
            before_sharing,
            copy,
        }
    }

    /// The store goes back to a copy that does not have the permission.
    async fn lose_permission(&mut self) {
        self.visit.server.restore(&self.before_sharing).await;
        self.read(1).await.problem(404);
    }

    async fn restore(&mut self) {
        self.visit.server.clock.advance(TimeDelta::minutes(1));
        self.visit.server.restore(&self.copy).await;
    }

    /// The person approves a newer text, and then the store goes back to a copy without it.
    async fn lose_newest(&mut self) {
        self.write(NEWER).await;
        self.restore().await;
    }

    fn now(&self) -> DateTime<Utc> {
        self.visit.server.clock.now()
    }

    async fn read(&self, received: u32) -> Exchange {
        let http = self.visit.http();
        http.read_received(&self.id, &self.token, received).await
    }

    async fn answer(&self, received: u32) -> Value {
        self.read(received).await.expect(200).body["answer"].clone()
    }

    async fn write(&self, text: &str) {
        let path = format!("/owner/answers/{}", self.id);
        let body = json!({"text": text});
        let http = self.visit.http();
        http.owner(Method::POST, &path, body).await.expect(200);
    }

    async fn delete(&self, what: &str) {
        let path = format!("/owner/{what}/{}", self.id);
        let http = self.visit.http();
        http.owner(Method::DELETE, &path, Value::Null)
            .await
            .expect(204);
    }

    fn path(&self) -> String {
        format!("/permissions/{}", self.id)
    }

    async fn page(&self) -> String {
        page(self.visit.get(&self.path()).await, 200).await
    }

    async fn press(&self, markup: &str, action: &str) {
        decide(&self.visit, &self.path(), markup, action).await;
    }

    async fn events(&self, kind: &str) -> Vec<Value> {
        let mut events = self.visit.http().history().await;
        events.retain(|event| event["kind"] == kind);
        events
    }
}

#[tokio::test]
async fn a_permission_that_was_stopped_stays_stopped() {
    for mode in [Sharing::KeepCurrent, Sharing::ShareOnce] {
        let mut shared = Copied::start(mode).await;
        shared.delete("permissions").await;
        let stopped_at = shared.now();
        // The share-once permission would have ended by now, and the stop still comes first.
        shared.visit.server.clock.advance(TimeDelta::minutes(20));
        shared.restore().await;

        let read = shared.read(1).await.expect(200);
        assert_eq!(read.body["status"], "revoked");
        assert_eq!(read.body["answer"], Value::Null);
        let stops = shared.events("revoked").await;
        assert_eq!(stops.len(), 1);
        assert_eq!(time(&stops[0]["at"]), stopped_at);
        assert!(
            shared
                .page()
                .await
                .contains("You stopped on Tue 1 Dec · 12:01.")
        );
    }
}

#[tokio::test]
async fn a_stop_counts_while_the_store_has_lost_the_permission() {
    for can_save in [true, false] {
        let mut shared = Copied::start(Sharing::KeepCurrent).await;
        let open = shared.page().await;
        shared.lose_permission().await;
        let stopped_at = shared.now();
        let stop = format!("{}/stop", shared.path());
        let form = format!("csrf={}", csrf(&open));
        if !can_save {
            shared.visit.server.stop_saving();
            page(shared.visit.post(&stop, &form).await, 500).await;
            shared.visit.server.save_again();
            shared.visit.server.clock.advance(TimeDelta::minutes(1));
        }
        for _ in 0..2 {
            let stopped = page(shared.visit.post(&stop, &form).await, 200).await;
            assert!(stopped.contains("You stopped sharing."));
            shared.visit.server.clock.advance(TimeDelta::minutes(1));
        }
        let while_lost = shared.events("revoked").await;

        shared.restore().await;
        let read = shared.read(1).await.expect(200);
        assert_eq!(read.body["status"], "revoked");
        for stops in [while_lost, shared.events("revoked").await] {
            assert_eq!(stops.len(), 1, "{can_save}");
            assert_eq!(stops[0]["permission"], shared.id);
            assert_eq!(time(&stops[0]["at"]), stopped_at);
        }
    }
}

#[tokio::test]
async fn the_history_has_a_stop_from_before_the_store_lost_the_permission() {
    let mut shared = Copied::start(Sharing::KeepCurrent).await;
    shared.delete("permissions").await;
    let stopped_at = shared.now();
    shared.visit.server.clock.advance(TimeDelta::minutes(1));
    shared.lose_permission().await;
    let stops = shared.events("revoked").await;
    assert_eq!(stops.len(), 1);
    assert_eq!(stops[0]["permission"], shared.id);
    assert_eq!(time(&stops[0]["at"]), stopped_at);
}

/// The copy is from before Bento's first read, so the agent removes the permission as unread.
#[tokio::test]
async fn a_stop_or_a_newer_yes_counts_while_the_store_has_lost_the_first_read() {
    for stops in [true, false] {
        let mut visit = Visit::sign_in(Server::start().await).await;
        let token = BENTO.token(visit.http()).await;
        let asked = request(visit.http(), &token).await;
        let yes = BENTO.share(Sharing::KeepCurrent);
        let id = permission_from(&destination(visit.http().decide(&asked, yes).await));
        let before_first_read = visit.server.copy_store();
        let read = visit.http().read_with_request(&id, &token, &asked).await;
        read.expect(200);
        let after_first_read = visit.server.copy_store();

        visit.server.restore(&before_first_read).await;
        visit.server.clock.advance(TimeDelta::minutes(15));
        let read = visit.http().read_with_request(&id, &token, &asked).await;
        read.problem(404);
        if stops {
            let path = format!("/owner/permissions/{id}");
            let stop = visit.http().owner(Method::DELETE, &path, Value::Null).await;
            stop.expect(204);
        } else {
            let asked = request(visit.http(), &token).await;
            let yes = BENTO.share(Sharing::KeepCurrent);
            visit.http().decide(&asked, yes).await.expect(200);
        }

        visit.server.restore(&after_first_read).await;
        let read = visit.http().read_received(&id, &token, 1).await;
        assert_eq!(read.expect(200).body["status"], "revoked", "{stops}");
    }
}

#[tokio::test]
async fn a_stop_after_sharing_once_had_ended_changes_nothing() {
    let mut shared = Copied::start(Sharing::ShareOnce).await;
    shared.lose_permission().await;
    shared.visit.server.clock.advance(TimeDelta::minutes(20));
    shared.delete("permissions").await;
    shared.restore().await;
    assert_eq!(shared.read(1).await.expect(200).body["status"], "expired");
    assert!(shared.events("revoked").await.is_empty());
}

#[tokio::test]
async fn an_answer_that_was_set_aside_stays_aside() {
    let mut shared = Copied::start(Sharing::KeepCurrent).await;
    shared.delete("answers").await;
    let set_aside_at = shared.now();
    shared.restore().await;

    let read = shared.read(1).await.expect(200);
    assert_eq!(read.body["status"], "active");
    assert_eq!(read.body["answer"], Value::Null);
    let set_aside = shared.events("setAside").await;
    assert_eq!(set_aside.len(), 1);
    assert_eq!(time(&set_aside[0]["at"]), set_aside_at);
    let markup = shared.page().await;
    assert!(markup.contains("You set the answer aside on Tue 1 Dec · 12:01."));
    assert!(!markup.contains("Waiting for you"));

    shared.write(NEWER).await;
    let answer = shared.answer(1).await;
    assert_eq!(answer["text"], NEWER);
    assert_eq!(answer["version"], 2);
}

/// The page about a lost text says that the answer is set aside if the person does not send that text.
#[tokio::test]
async fn an_answer_set_aside_while_the_store_has_lost_the_permission_stays_aside() {
    for on_the_page in [true, false] {
        let mut shared = Copied::start(Sharing::KeepCurrent).await;
        shared.write(NEWER).await;
        let newest = shared.visit.server.copy_store();
        shared.restore().await;
        let question = shared.page().await;
        assert!(question.contains(LOST));
        shared.lose_permission().await;
        let set_aside_at = shared.now();
        if on_the_page {
            let refused = press(&shared.visit, &shared.path(), &question, "aside").await;
            page(refused, 200).await;
        } else {
            shared.delete("answers").await;
        }

        shared.visit.server.clock.advance(TimeDelta::minutes(1));
        shared.visit.server.restore(&newest).await;
        assert_eq!(shared.answer(1).await, Value::Null, "{on_the_page}");
        let set_aside = shared.events("setAside").await;
        assert_eq!(set_aside.len(), 1);
        assert_eq!(time(&set_aside[0]["at"]), set_aside_at);
    }
}

#[tokio::test]
async fn sharing_once_still_ends_after_the_answer_was_set_aside() {
    let mut shared = Copied::start(Sharing::ShareOnce).await;
    shared.delete("answers").await;
    shared.restore().await;
    assert_eq!(shared.answer(1).await, Value::Null);
    shared.visit.server.clock.advance(TimeDelta::minutes(10));
    for _ in 0..2 {
        let read = shared.read(1).await.expect(200);
        assert_eq!(read.body["status"], "expired");
        assert_eq!(read.body["answer"], Value::Null);
        shared.restore().await;
    }
}

#[tokio::test]
async fn what_the_person_did_holds_when_the_store_could_not_save_it() {
    for stops in [true, false] {
        let shared = Copied::start(Sharing::KeepCurrent).await;
        let http = shared.visit.http();
        let open = request(http, &shared.token).await;
        shared.visit.server.stop_saving();
        let failed = if stops {
            let path = format!("/owner/permissions/{}", shared.id);
            http.owner(Method::DELETE, &path, Value::Null).await
        } else {
            http.decide(&open, json!({"decision": "doNotShare"})).await
        };
        failed.problem(500);
        shared.visit.server.save_again();

        let read = shared.read(1).await.expect(200);
        let status = if stops { "revoked" } else { "active" };
        assert_eq!(read.body["status"], status);
        let decision = http.decide(&open, BENTO.share(Sharing::ShareOnce)).await;
        decision.expect(if stops { 200 } else { 404 });
    }
}

#[derive(Clone, Copy, Debug)]
enum Choice {
    Send,
    Refuse,
    Write,
    SetAside,
    Stop,
}

#[tokio::test]
async fn a_lost_text_gives_no_answer_until_the_person_chooses() {
    for mode in [Sharing::KeepCurrent, Sharing::ShareOnce] {
        for choice in [
            Choice::Send,
            Choice::Refuse,
            Choice::Write,
            Choice::SetAside,
            Choice::Stop,
        ] {
            let mut shared = Copied::start(mode).await;
            shared.write("A text that Bento never read.").await;
            shared.write(NEWER).await;
            assert_eq!(shared.answer(1).await["version"], 3);
            shared.restore().await;

            let before = shared.visit.http().history().await;
            shared.read(3).await.problem(503);
            assert_eq!(shared.visit.http().history().await, before);
            let home = page(shared.visit.get("/").await, 200).await;
            assert!(home.contains("A text is waiting for you"));
            let markup = shared.page().await;
            assert!(markup.contains(LOST));
            assert!(markup.contains(BENTO.answer));
            assert!(markup.contains("Bento gets no answer until you choose."));

            let (text, version) = match choice {
                Choice::Send => {
                    shared.press(&markup, "send").await;
                    (json!(BENTO.answer), json!(4))
                }
                Choice::Refuse => {
                    shared.press(&markup, "aside").await;
                    (Value::Null, Value::Null)
                }
                Choice::Write => {
                    shared.write("I like rice.").await;
                    (json!("I like rice."), json!(4))
                }
                Choice::SetAside => {
                    shared.delete("answers").await;
                    (Value::Null, Value::Null)
                }
                Choice::Stop => {
                    shared.delete("permissions").await;
                    (Value::Null, Value::Null)
                }
            };
            let read = shared.read(3).await.expect(200);
            let answer = &read.body["answer"];
            assert_eq!(answer["text"], text, "{choice:?}");
            assert_eq!(answer["version"], version, "{choice:?}");
            let stopped = matches!(choice, Choice::Stop);
            let status = if stopped { "revoked" } else { "active" };
            assert_eq!(read.body["status"], status, "{choice:?}");
            let set_aside = matches!(choice, Choice::Refuse | Choice::SetAside);
            assert_eq!(
                shared.events("setAside").await.len(),
                usize::from(set_aside),
                "{choice:?}"
            );
            assert!(!shared.page().await.contains("Waiting for you"));
        }
    }
}

#[tokio::test]
async fn the_page_for_a_lost_text_says_what_happened() {
    let mut shared = Copied::start(Sharing::KeepCurrent).await;
    shared.lose_newest().await;
    record("after-restore", shared.visit.get(&shared.path()).await).await;
}

#[tokio::test]
async fn a_choice_about_a_lost_text_is_not_one_for_a_newer_permission() {
    let mut shared = Copied::start(Sharing::KeepCurrent).await;
    shared.lose_newest().await;
    let (older, question) = (shared.path(), shared.page().await);
    shared.id = shared.share_again().await.id;
    shared.answer(1).await;
    shared.copy = shared.visit.server.copy_store();
    shared.lose_newest().await;

    // Both pages ask about the same words.
    page(press(&shared.visit, &older, &question, "aside").await, 200).await;
    let markup = shared.page().await;
    assert!(markup.contains(LOST));
    assert_eq!(posted(&markup, "words"), posted(&question, "words"));
    shared.read(2).await.problem(503);
}

#[tokio::test]
async fn a_choice_about_a_lost_text_holds_when_the_same_copy_comes_back_again() {
    let mut shared = Copied::start(Sharing::KeepCurrent).await;
    shared.write(NEWER).await;
    for version in [3, 4] {
        shared.restore().await;
        let markup = shared.page().await;
        shared.press(&markup, "send").await;
        assert_eq!(shared.answer(version - 1).await["version"], version);
    }
    shared.restore().await;
    let markup = shared.page().await;
    // The page from before one more restore asks the same question.
    shared.restore().await;
    shared.press(&markup, "aside").await;
    shared.restore().await;
    assert_eq!(shared.answer(4).await, Value::Null);
}

#[tokio::test]
async fn a_second_press_that_was_lost_does_not_bring_the_question_about_a_lost_text_back() {
    let mut shared = Copied::start(Sharing::KeepCurrent).await;
    shared.lose_newest().await;
    let markup = shared.page().await;
    shared.press(&markup, "aside").await;
    let history = shared.visit.http().history().await;
    shared.visit.server.stop_saving();
    let again = press(&shared.visit, &shared.path(), &markup, "aside").await;
    page(again, 500).await;
    shared.visit.server.save_again();

    assert_eq!(shared.visit.http().history().await, history);
    assert_eq!(shared.answer(2).await, Value::Null);
}

#[tokio::test]
async fn a_question_about_a_lost_text_stands_while_the_person_decides_something_else() {
    let mut shared = Copied::start(Sharing::KeepCurrent).await;
    shared.lose_newest().await;
    let markup = shared.page().await;
    let http = shared.visit.http();
    let other = request(http, &shared.token).await;
    shared.visit.server.stop_saving();
    let no = http.decide(&other, json!({"decision": "doNotShare"}));
    no.await.problem(500);
    shared.visit.server.save_again();

    shared.press(&markup, "send").await;
    assert_eq!(shared.answer(2).await["version"], 3);
    assert_eq!(shared.events("held").await.len(), 1);
}

#[tokio::test]
async fn a_text_approved_after_the_answer_was_set_aside_is_lost_too() {
    for copy_is_aside in [true, false] {
        let mut shared = Copied::start(Sharing::KeepCurrent).await;
        shared.delete("answers").await;
        if copy_is_aside {
            shared.copy = shared.visit.server.copy_store();
        }
        shared.lose_newest().await;
        shared.read(2).await.problem(503);
        let markup = shared.page().await;
        assert!(markup.contains(LOST));
        assert!(markup.contains("Bento gets no answer until you choose."));
        shared.press(&markup, "aside").await;
        assert_eq!(shared.answer(2).await, Value::Null);
    }
}

#[tokio::test]
async fn an_answer_that_was_set_aside_twice_is_in_the_history_once() {
    let mut shared = Copied::start(Sharing::KeepCurrent).await;
    shared.delete("answers").await;
    let history = shared.visit.http().history().await;
    shared.copy = shared.visit.server.copy_store();
    shared.delete("answers").await;
    assert_eq!(shared.visit.http().history().await, history);

    // Only the second time is lost.
    shared.restore().await;
    assert_eq!(shared.visit.http().history().await, history);
}

#[tokio::test]
async fn a_lost_text_stops_waiting_when_the_sharing_ends() {
    let mut shared = Copied::start(Sharing::ShareOnce).await;
    shared.lose_newest().await;
    let markup = shared.page().await;
    shared.visit.server.clock.advance(TimeDelta::minutes(10));
    let read = shared.read(2).await.expect(200);
    assert_eq!(read.body["status"], "expired");
    let home = page(shared.visit.get("/").await, 200).await;
    assert!(!home.contains("A text is waiting for you"));
    let late = press(&shared.visit, &shared.path(), &markup, "send").await;
    let late = page(late, 200).await;
    assert!(late.contains("that text was no longer waiting for you."));
}

#[tokio::test]
async fn a_request_counts_once_even_if_its_decision_was_lost() {
    let mut shared = Copied::start(Sharing::KeepCurrent).await;
    let http = shared.visit.http();
    let yes = TIFFIN.request(http, &shared.token).await;
    let no = request(http, &shared.token).await;
    shared.copy = shared.visit.server.copy_store();
    let approved = http.decide(&yes, TIFFIN.share(Sharing::KeepCurrent)).await;
    let lost = permission_from(&destination(approved));
    let refusal = json!({"decision": "doNotShare"});
    http.decide(&no, refusal).await.expect(200);
    shared.restore().await;

    let http = shared.visit.http();
    for request in [&yes, &no] {
        let again = http.decide(request, BENTO.share(Sharing::KeepCurrent));
        again.await.problem(404);
        let path = format!("{CONNECT}{request}");
        let markup = page(shared.visit.get(&path).await, 404).await;
        assert!(markup.contains("There is nothing to decide here."));
    }
    let read = http.read_with_request(&lost, &shared.token, &yes).await;
    read.problem(404);
    let decided: Vec<_> = shared
        .events("decisionLost")
        .await
        .iter()
        .map(|event| (event["request"].clone(), event["permission"].clone()))
        .collect();
    assert_eq!(
        decided,
        [(json!(yes), json!(lost)), (json!(no), Value::Null)]
    );
    // The history also has a stop that comes now.
    let stop = format!("/owner/permissions/{lost}");
    let stopped = http.owner(Method::DELETE, &stop, Value::Null).await;
    stopped.expect(204);
    let stops = shared.events("revoked").await;
    assert_eq!(stops.len(), 1);
    assert_eq!(stops[0]["permission"], lost);
    // The other permission was not touched, so it goes on.
    assert_eq!(shared.answer(1).await["version"], 1);
}

impl Copied {
    /// Shares an answer to the same question again, and Bento reads it.
    async fn share_again(&self) -> Connected {
        let http = self.visit.http();
        let terms = Terms::new(600, 60);
        BENTO
            .connect(http, &self.token, terms, Sharing::KeepCurrent)
            .await
    }

    async fn status(&self, id: &str) -> Value {
        let read = self.visit.http().read_received(id, &self.token, 1).await;
        read.expect(200).body["status"].clone()
    }
}

#[tokio::test]
async fn a_replaced_permission_stays_replaced() {
    for mode in [Sharing::KeepCurrent, Sharing::ShareOnce] {
        let mut shared = Copied::start(mode).await;
        let newer = shared.share_again().await;
        let replaced_at = shared.now();
        shared.restore().await;

        assert_eq!(shared.status(&shared.id).await, "revoked");
        let replaced = shared.events("replaced").await;
        assert_eq!(replaced.len(), 1);
        assert_eq!(replaced[0]["permission"], shared.id);
        assert_eq!(replaced[0]["by"], newer.id);
        assert_eq!(time(&replaced[0]["at"]), replaced_at);
        let markup = shared.page().await;
        assert!(
            markup.contains("You shared an answer to this question again on Tue 1 Dec · 12:01")
        );

        // The copy does not know the newer one, so nobody can read it any more.
        let http = shared.visit.http();
        let lost = http.read_received(&newer.id, &shared.token, 1).await;
        lost.problem(404);
    }
}

#[tokio::test]
async fn a_yes_also_ends_a_permission_that_the_store_lost() {
    let mut shared = Copied::start(Sharing::KeepCurrent).await;
    let lost = shared.share_again().await;
    let with_lost = shared.visit.server.copy_store();
    shared.restore().await;
    let last = shared.share_again().await;
    assert_eq!(shared.status(&last.id).await, "active");
    let while_lost = shared.events("replaced").await;

    // A copy that has the lost one again does not bring it back.
    shared.copy = with_lost;
    shared.restore().await;
    assert_eq!(shared.status(&lost.id).await, "revoked");
    for replaced in [while_lost, shared.events("replaced").await] {
        let by: Vec<_> = replaced.iter().map(|event| &event["by"]).collect();
        assert_eq!(by, [&json!(lost.id), &json!(last.id)]);
    }
}

/// The person stops on the page of the answer that the lost one had replaced.
#[tokio::test]
async fn a_stop_counts_for_the_last_answer_that_the_store_lost() {
    for lost_both in [false, true] {
        let mut shared = Copied::start(Sharing::KeepCurrent).await;
        let open = shared.page().await;
        let last = shared.share_again().await;
        let with_last = shared.visit.server.copy_store();
        if lost_both {
            shared.lose_permission().await;
        } else {
            shared.restore().await;
        }
        let stop = format!("{}/stop", shared.path());
        let form = format!("csrf={}", csrf(&open));
        let stopped = shared.visit.post(&stop, &form).await;
        let status = if lost_both { 200 } else { 303 };
        page(stopped, status).await;
        let while_lost = shared.events("revoked").await;

        shared.copy = with_last;
        shared.restore().await;
        assert_eq!(shared.status(&last.id).await, "revoked", "{lost_both}");
        for stops in [while_lost, shared.events("revoked").await] {
            assert_eq!(stops.len(), 1, "{lost_both}");
            assert_eq!(stops[0]["permission"], last.id);
        }
    }
}

#[tokio::test]
async fn setting_the_older_answer_aside_leaves_the_newer_one_while_the_store_has_lost_both() {
    let mut shared = Copied::start(Sharing::KeepCurrent).await;
    shared.lose_newest().await;
    let (older, question) = (shared.path(), shared.page().await);
    let older_answer = format!("/owner/answers/{}", shared.id);
    shared.id = shared.share_again().await.id;
    let newest = shared.visit.server.copy_store();
    shared.lose_permission().await;

    page(press(&shared.visit, &older, &question, "aside").await, 200).await;
    let http = shared.visit.http();
    let set_aside = http.owner(Method::DELETE, &older_answer, Value::Null).await;
    set_aside.problem(404);

    shared.visit.server.restore(&newest).await;
    assert_eq!(shared.answer(1).await["version"], 1);
}

#[tokio::test]
async fn a_copy_that_lost_nothing_changes_nothing() {
    let mut shared = Copied::start(Sharing::KeepCurrent).await;
    shared.write(NEWER).await;
    let open = request(shared.visit.http(), &shared.token).await;
    let history = shared.visit.http().history().await;
    shared.copy = shared.visit.server.copy_store();
    shared.restore().await;
    assert_eq!(shared.visit.http().history().await, history);
    assert_eq!(shared.answer(1).await["version"], 2);
    let http = shared.visit.http();
    let decision = http.decide(&open, BENTO.share(Sharing::ShareOnce)).await;
    decision.expect(200);
}

/// A tool that reads the store can hold it for longer than the agent waits.
#[tokio::test]
async fn a_yes_that_failed_because_another_program_read_the_store_can_be_repeated() {
    let shared = Copied::start(Sharing::KeepCurrent).await;
    let http = shared.visit.http();
    let open = request(http, &shared.token).await;
    let reader = rusqlite::Connection::open(shared.visit.server.store_path()).unwrap();
    let read = "BEGIN; SELECT count(*) FROM notes;";
    reader.execute_batch(read).unwrap();
    let owner = shared.visit.server.data.path().join("owner-token");
    let owner = std::fs::read_to_string(owner).unwrap();
    let yes = http
        .page(Method::POST, &format!("/owner/requests/{open}"))
        .timeout(Duration::from_secs(20))
        .bearer_auth(owner.trim())
        .json(&BENTO.share(Sharing::KeepCurrent));
    assert_eq!(yes.send().await.unwrap().status(), 500);
    reader.execute_batch("COMMIT").unwrap();

    let again = http.decide(&open, BENTO.share(Sharing::KeepCurrent));
    again.await.expect(200);
}

#[tokio::test]
async fn a_page_from_before_a_restore_cannot_approve_another_text() {
    let script = Script::new(&[FIRST, SECOND]);
    let mut visit = Visit::start(script).await;
    let token = BENTO.token(visit.http()).await;
    let id = request(visit.http(), &token).await;
    let path = format!("{CONNECT}{id}");
    let copy = visit.server.copy_store();
    let old = page(visit.get(&path).await, 200).await;
    let other = Script::new(&["I like oysters.", SECOND]);
    visit.server.restore_with(&copy, other, None).await;
    let new = page(visit.get(&path).await, 200).await;
    assert!(new.contains("I like oysters."));

    let approve = |markup: &str| {
        format!(
            "{}&decision=share&mode=once&keep=0",
            checked_preview(markup)
        )
    };
    let shown = out_of_date(&visit, &path, &approve(&old)).await;
    assert!(shown.contains("I like oysters."));
    let shared = visit.post(&path, &approve(&new)).await;
    super::choice::destination(shared, &id).await;
}
