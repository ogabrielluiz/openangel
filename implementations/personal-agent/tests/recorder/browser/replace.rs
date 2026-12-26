//! Rule 5: one yes ends the older permission for the same question.

use std::collections::BTreeSet;

use chrono::TimeDelta;
use serde_json::{Value, json};

use super::{choice::destination, pages::record, permission::share, *};

const NAMED: &str = "If you share this one, that one ends.";

async fn active(http: &Http) -> BTreeSet<String> {
    let listed = http.owner(Method::GET, "/owner/permissions", Value::Null);
    let listed = listed.await.expect(200).body["permissions"].clone();
    let listed = listed.as_array().unwrap().iter();
    listed
        .filter(|permission| permission["status"] == "active")
        .map(|permission| field(permission, "id"))
        .collect()
}

/// Which permission each replaced one gave way to.
async fn replaced(http: &Http) -> Vec<(String, String)> {
    let history = http.history().await;
    let events = history.iter().filter(|event| event["kind"] == "replaced");
    events
        .map(|event| (field(event, "permission"), field(event, "by")))
        .collect()
}

#[tokio::test]
async fn one_yes_ends_the_older_permission() {
    for (mode, until) in [
        ("current", "kept current every 1\u{a0}minute"),
        ("once", "until Tue 1 Dec"),
    ] {
        let visit = Visit::start(Script::new(&[FIRST])).await;
        let http = visit.http();
        let token = BENTO.token(http).await;
        let (asked, older) = share(&visit, &BENTO, &token, mode).await;
        let read = http.read_with_request(&older, &token, &asked).await;
        read.expect(200);
        visit.server.clock.advance(TimeDelta::seconds(30));

        let next = Asked::open(&visit, &BENTO, &token).await;
        assert!(next.markup.contains(&format!(
            "You already share <a href=\"/permissions/{older}\">an answer to this question</a> with Bento, {until}. <b>{NAMED}</b>"
        )));
        assert!(next.markup.contains("If you don’t share, nothing changes."));
        let newer = next.approve(&visit, "keep=0").await;

        assert_eq!(active(http).await, [newer.clone()].into());
        // The company learns that the permission ended, and not why.
        let read = http.read_received(&older, &token, 1).await.expect(200);
        let ended = json!({
            "status": "revoked", "question": BENTO.question, "purpose": BENTO.purpose,
            "askBy": read.body["askBy"], "answer": null,
        });
        assert_eq!(read.body, ended);
        let answer = http.read_with_request(&newer, &token, &next.request).await;
        let answer = answer.expect(200).body["answer"].clone();
        assert_eq!(
            (&answer["text"], &answer["version"]),
            (&json!(FIRST), &json!(1))
        );

        let history = http.history().await;
        let kinds: Vec<_> = history.iter().map(|event| field(event, "kind")).collect();
        let at = kinds.iter().position(|kind| kind == "replaced").unwrap();
        assert_eq!(kinds[at + 1], "shared");
        assert_eq!(history[at]["at"], history[at + 1]["at"]);
        assert_eq!(replaced(http).await, [(older.clone(), newer)]);
        assert!(!kinds.contains(&"revoked".to_owned()));

        let ended = visit.get(&format!("/permissions/{older}")).await;
        let ended = if mode == "current" {
            record("current-replaced", ended).await
        } else {
            page(ended, 200).await
        };
        assert!(ended.contains("You shared an answer to this question again on Tue 1 Dec · 12:00, so this one ended. Bento had to stop using it within 10\u{a0}seconds."));
        assert!(!ended.contains(">Stop sharing<"));
        let home = page(visit.get("/").await, 200).await;
        assert!(home.contains("Replaced on Tue 1 Dec"));
    }
}

#[derive(Clone, Copy, Debug)]
enum Meanwhile {
    Shared,
    SharedAgain,
    Stopped,
    RanOut,
}

#[tokio::test]
async fn a_yes_counts_only_for_the_permission_on_the_page() {
    for meanwhile in [
        Meanwhile::Shared,
        Meanwhile::SharedAgain,
        Meanwhile::Stopped,
        Meanwhile::RanOut,
    ] {
        let visit = Visit::start(Script::new(&[FIRST])).await;
        let http = visit.http();
        let token = BENTO.token(http).await;
        let older = match meanwhile {
            Meanwhile::Shared => None,
            Meanwhile::RanOut => Some(share(&visit, &BENTO, &token, "once").await.1),
            _ => Some(share(&visit, &BENTO, &token, "current").await.1),
        };
        let other = Asked::open(&visit, &BENTO, &token).await;
        let opened = Asked::open(&visit, &BENTO, &token).await;
        assert_eq!(posted(&opened.markup, "replaces"), older.as_deref());

        let now = match meanwhile {
            Meanwhile::Shared | Meanwhile::SharedAgain => {
                Some(other.approve(&visit, "keep=0").await)
            }
            Meanwhile::Stopped => {
                end(&visit, &older.unwrap()).await;
                None
            }
            Meanwhile::RanOut => {
                visit.server.clock.advance(TimeDelta::minutes(1));
                None
            }
        };
        let before = http.history().await;
        let path = &opened.path;
        let reply = visit.post(path, &yes(&opened.markup, "keep=0")).await;
        assert!(!reply.headers().contains_key(header::REFRESH));
        let look = if matches!(meanwhile, Meanwhile::SharedAgain) {
            record("share-not-counted", reply).await
        } else {
            page(reply, 200).await
        };
        assert_eq!(http.history().await, before, "{meanwhile:?}");
        assert!(look.contains(OUT_OF_DATE), "{meanwhile:?}");
        assert_eq!(posted(&look, "replaces"), now.as_deref(), "{meanwhile:?}");
        assert_eq!(look.contains(NAMED), now.is_some(), "{meanwhile:?}");
        // The person's own choices are still there.
        assert!(look.contains("name=\"mode\" value=\"current\" checked"));
        assert!(look.contains("name=\"see-first\" value=\"yes\">"));
        let again = page(visit.get(path).await, 200).await;
        assert!(!again.contains(OUT_OF_DATE));

        let ended = replaced(http).await.len();
        let looked = Asked {
            markup: look,
            ..opened
        };
        let newer = looked.approve(&visit, "keep=0").await;
        assert_eq!(active(http).await, [newer.clone()].into());
        let last: Vec<_> = now.into_iter().map(|now| (now, newer.clone())).collect();
        assert_eq!(replaced(http).await[ended..], last, "{meanwhile:?}");
    }
}

#[tokio::test]
async fn a_yes_for_an_unknown_permission_does_not_count() {
    let visit = Visit::start(Script::new(&[FIRST])).await;
    let token = BENTO.token(visit.http()).await;
    let asked = Asked::open(&visit, &BENTO, &token).await;
    for unknown in ["", "p_other"] {
        let form = format!("{}&replaces={unknown}", yes(&asked.markup, "keep=0"));
        out_of_date(&visit, &asked.path, &form).await;
        assert!(active(visit.http()).await.is_empty(), "{unknown}");
    }
}

async fn typed(http: &Http, token: &str, body: Value) -> String {
    let asked = http.ask(Some(token), body).await.expect(201);
    let decision = BENTO.share(Sharing::KeepCurrent);
    let decided = http.decide(&field(&asked.body, "request"), decision).await;
    permission_from(&crate::support::destination(decided))
}

#[tokio::test]
async fn only_a_yes_to_the_same_question_replaces() {
    let server = Server::start().await;
    let http = &server.http;
    let bento = BENTO.token(http).await;
    let tiffin = TIFFIN.token(http).await;
    let same = BENTO.ask_body(Terms::new(60, 10));
    let first = typed(http, &bento, same.clone()).await;
    let mut others = BTreeSet::from([typed(http, &tiffin, same.clone()).await]);
    for member in ["account", "question", "purpose"] {
        let mut other = same.clone();
        other[member] = json!(field(&same, member).to_uppercase());
        others.insert(typed(http, &bento, other).await);
    }
    assert_eq!(others.len(), 4);
    assert!(replaced(http).await.is_empty());
    assert_eq!(active(http).await, &others | &[first.clone()].into());

    // Other periods do not make it another question.
    let newest = typed(http, &bento, BENTO.ask_body(Terms::new(3600, 300))).await;
    assert_eq!(replaced(http).await, [(first, newest.clone())]);
    assert_eq!(active(http).await, &others | &[newest].into());

    // Neither does white space, which can look the same on a screen.
    for member in ["account", "question", "purpose"] {
        let text = field(&same, member);
        let (first, rest) = text.split_at(1);
        for spaced in [
            format!("{text} "),
            format!("\u{a0}{text}"),
            format!("{first}\u{200a}{rest}"),
            text.replace(' ', "  "),
        ] {
            let mut body = same.clone();
            body[member] = json!(spaced);
            let newest = typed(http, &bento, body).await;
            assert_eq!(active(http).await, &others | &[newest].into(), "{spaced:?}");
        }
    }
}

#[tokio::test]
async fn a_question_that_looks_the_same_keeps_what_the_person_removed() {
    let visit = Visit::start(Script::new(&[FIRST, SECOND])).await;
    let token = BENTO.token(visit.http()).await;
    let (_, older) = share(&visit, &BENTO, &token, "current").await;
    for member in ["account", "question", "purpose"] {
        let mut body = BENTO.ask_body(Terms::new(60, 10));
        body[member] = json!(format!("{} ", field(&body, member)));
        let asked = Asked::with(&visit, &token, body).await;
        assert!(
            asked
                .markup
                .contains(&format!("<a href=\"/permissions/{older}\">"))
        );
        assert!(
            asked
                .markup
                .contains(&format!("<li><span>{SECOND}</span><button"))
        );
    }
}

/// Why the browser that said yes can no longer go back.
#[derive(Clone, Copy, Debug)]
enum Over {
    Read,
    Stopped,
    Replaced,
    NeverRead,
}

#[tokio::test]
async fn the_browser_that_said_yes_can_go_back_until_the_first_read() {
    for over in [Over::Read, Over::Stopped, Over::Replaced, Over::NeverRead] {
        let mut visit = Visit::start(Script::new(&[FIRST])).await;
        let token = BENTO.token(visit.http()).await;
        let (_, older) = share(&visit, &BENTO, &token, "current").await;
        let asked = Asked::open(&visit, &BENTO, &token).await;
        let (path, form) = (&asked.path, yes(&asked.markup, "keep=0"));
        let first = destination(visit.post(path, &form).await, &asked.request).await;
        let (address, newer) = (&first.0, first.1.clone().unwrap());
        let before = visit.http().history().await;

        // A browser shows only the reply to the last press, here the second one of a double click.
        let second = destination(visit.post(path, &form).await, &asked.request).await;
        assert_eq!(second, first);

        // Any other press or visit asks for something else, so the person chooses where to go.
        let hidden = checked_preview(&asked.markup);
        let mut replies = vec![visit.get(path).await];
        for other in ["share&mode=once&keep=0", "none", "look"] {
            let form = format!("{hidden}&decision={other}");
            replies.push(visit.post(path, &form).await);
        }
        for reply in replies {
            assert!(!reply.headers().contains_key(header::REFRESH));
            let shown = page(reply, 200).await;
            assert!(shown.contains("You already shared an answer with Bento"));
            let back = format!("href=\"{}\">Go back", address.replace('&', "&amp;"));
            assert!(shown.contains(&back));
            assert!(shown.contains(&format!("href=\"/permissions/{newer}\">See what")));
        }
        if matches!(over, Over::Read) {
            record("request-unread", visit.get(path).await).await;
        }

        // The id of the permission is only for the browser that said yes.
        let code = code(&visit.server);
        let other = signed_in_cookie(visit.http(), &code).await;
        let mine = std::mem::replace(&mut visit.cookie, other);
        nothing_to_decide(&visit, &asked).await;
        visit.cookie = mine;
        let http = visit.http();
        assert_eq!(http.history().await, before);
        assert_eq!(replaced(http).await, [(older, newer.clone())]);

        match over {
            Over::Read => {
                let read = http.read_with_request(&newer, &token, &asked.request);
                read.await.expect(200);
            }
            Over::Stopped => end(&visit, &newer).await,
            Over::Replaced => {
                share(&visit, &BENTO, &token, "current").await;
            }
            Over::NeverRead => visit.server.clock.advance(TimeDelta::minutes(15)),
        }
        nothing_to_decide(&visit, &asked).await;
    }
}

/// The person visits the page of a request, and presses Share on the page that they had open.
async fn nothing_to_decide(visit: &Visit, asked: &Asked) {
    let home = page(visit.get("/").await, 200).await;
    let form = yes(&asked.markup, "keep=0").replace(csrf(&asked.markup), csrf(&home));
    for reply in [
        visit.get(&asked.path).await,
        visit.post(&asked.path, &form).await,
    ] {
        let shown = page(reply, 404).await;
        assert!(shown.contains("There is nothing to decide here."));
    }
}

#[tokio::test]
async fn a_second_press_leads_back_even_if_sharing_once_has_ended() {
    let visit = Visit::start(Script::new(&[FIRST])).await;
    let http = visit.http();
    let token = BENTO.token(http).await;
    let asked = Asked::with(&visit, &token, BENTO.ask_body(Terms::new(2, 10))).await;
    let form = yes_as(&asked.markup, "mode=once", "keep=0");
    let first = destination(visit.post(&asked.path, &form).await, &asked.request).await;
    visit.server.clock.advance(TimeDelta::seconds(2));
    let second = destination(visit.post(&asked.path, &form).await, &asked.request).await;
    assert_eq!(second, first);
    let id = first.1.unwrap();
    let read = http.read_with_request(&id, &token, &asked.request).await;
    assert_eq!(read.expect(200).body["status"], "expired");
}

#[tokio::test]
async fn a_yes_ends_the_open_requests_that_came_before_it() {
    for restored in [false, true] {
        let mut visit = Visit::start(Script::new(&[FIRST])).await;
        let token = BENTO.token(visit.http()).await;
        let early = Asked::open(&visit, &BENTO, &token).await;
        let other = Asked::open(&visit, &TIFFIN, &token).await;
        let chosen = Asked::open(&visit, &BENTO, &token).await;
        let refused = Asked::open(&visit, &BENTO, &token).await;
        // A no ends only its own request.
        let no = format!("{}&decision=none", checked_preview(&refused.markup));
        destination(visit.post(&refused.path, &no).await, &refused.request).await;
        let later = Asked::open(&visit, &BENTO, &token).await;
        page(visit.get(&early.path).await, 200).await;

        let copy = visit.server.copy_store();
        chosen.approve(&visit, "keep=0").await;
        let history = visit.http().history().await;
        let ended = history
            .iter()
            .filter(|event| event["kind"] == "requestReplaced");
        let ended: Vec<_> = ended
            .map(|event| (field(event, "request"), field(event, "by")))
            .collect();
        assert_eq!(ended, [(early.request.clone(), chosen.request.clone())]);
        if restored {
            visit.server.restore(&copy).await;
        }

        page(visit.get(&early.path).await, 404).await;
        let late = visit.post(&early.path, &yes(&early.markup, "keep=0")).await;
        page(late, 404).await;
        for open in [&other, &later] {
            page(visit.get(&open.path).await, 200).await;
        }
    }
}

/// How the older permission ended before the person shared again.
#[derive(Clone, Copy, Debug)]
enum Ended {
    Replaced,
    Stopped,
    RanOut,
}

#[tokio::test]
async fn the_page_of_an_ended_permission_leads_to_the_newer_one() {
    for ended in [Ended::Replaced, Ended::Stopped, Ended::RanOut] {
        let visit = Visit::start(Script::new(&[FIRST])).await;
        let token = BENTO.token(visit.http()).await;
        let mode = match ended {
            Ended::RanOut => "once",
            _ => "current",
        };
        let (_, older) = share(&visit, &BENTO, &token, mode).await;
        let path = format!("/permissions/{older}");
        let open = page(visit.get(&path).await, 200).await;
        match ended {
            Ended::Replaced => {}
            Ended::Stopped => end(&visit, &older).await,
            Ended::RanOut => visit.server.clock.advance(TimeDelta::minutes(1)),
        }
        let (_, newer) = share(&visit, &BENTO, &token, "current").await;
        let link = format!("<a href=\"/permissions/{newer}\">");

        // The person presses Stop sharing on the page that was open the whole time.
        assert!(open.contains(">Stop sharing<"));
        let stop = format!("{path}/stop");
        let form = format!("csrf={}", csrf(&open));
        let stopped = visit.post(&stop, &form).await;
        let stopped = match ended {
            Ended::Replaced => record("stop-replaced", stopped).await,
            _ => page(stopped, 200).await,
        };
        assert!(stopped.contains("Nothing was stopped, because this one had already ended."));
        let shown = page(visit.get(&path).await, 200).await;
        assert!(!shown.contains("Nothing was stopped"));
        for shown in [stopped, shown] {
            assert!(shown.contains(&link), "{ended:?}");
            assert!(!shown.contains("Nothing is sent"), "{ended:?}");
        }
        nothing_stopped(visit.http(), &older, &newer).await;

        end(&visit, &newer).await;
        let shown = page(visit.get(&path).await, 200).await;
        assert!(shown.contains("Nothing is sent"), "{ended:?}");
        assert!(!shown.contains(&link), "{ended:?}");
        assert_eq!(visit.post(&stop, &form).await.status(), 303);
        end(&visit, &older).await;
    }
}

/// A script that stops the older permission learns that the newer one goes on.
async fn nothing_stopped(http: &Http, older: &str, newer: &str) {
    let path = format!("/owner/permissions/{older}");
    let stopped = http.owner(Method::DELETE, &path, Value::Null).await;
    let told = field(&stopped.problem(409).body, "detail");
    assert!(told.contains("Nothing was stopped"));
    assert!(told.contains(newer));
    assert_eq!(active(http).await, [newer.to_owned()].into());
}

/// Bento never read the older answer, so the agent removed it after 15 minutes.
#[tokio::test]
async fn the_page_of_a_removed_permission_leads_to_the_newer_one() {
    let visit = Visit::start(Script::new(&[FIRST])).await;
    let http = visit.http();
    let token = BENTO.token(http).await;
    let (_, older) = share(&visit, &BENTO, &token, "current").await;
    let path = format!("/permissions/{older}");
    let open = page(visit.get(&path).await, 200).await;
    visit.server.clock.advance(TimeDelta::minutes(5));
    let (asked, newer) = share(&visit, &BENTO, &token, "current").await;
    let read = http.read_with_request(&newer, &token, &asked).await;
    read.expect(200);
    visit.server.clock.advance(TimeDelta::minutes(10));
    page(visit.get(&path).await, 404).await;

    let form = format!("csrf={}", csrf(&open));
    let stopped = visit.post(&format!("{path}/stop"), &form).await;
    let stopped = record("stop-removed", stopped).await;
    assert!(stopped.contains("Nothing was stopped, because this one had already ended."));
    assert!(stopped.contains(&format!("href=\"/permissions/{newer}\">See your newer")));
    nothing_stopped(http, &older, &newer).await;
}

#[tokio::test]
async fn an_unread_answer_that_is_removed_does_not_bring_the_older_one_back() {
    let visit = Visit::start(Script::new(&[FIRST])).await;
    let http = visit.http();
    let token = BENTO.token(http).await;
    let (asked, older) = share(&visit, &BENTO, &token, "current").await;
    http.read_with_request(&older, &token, &asked)
        .await
        .expect(200);
    let (asked, newer) = share(&visit, &BENTO, &token, "current").await;
    visit.server.clock.advance(TimeDelta::minutes(15));
    http.read_with_request(&newer, &token, &asked)
        .await
        .problem(404);
    let read = http.read_received(&older, &token, 1).await.expect(200);
    assert_eq!(read.body["status"], "revoked");
    let ended = page(visit.get(&format!("/permissions/{older}")).await, 200).await;
    assert!(ended.contains("Replaced on Tue 1 Dec"));

    let next = Asked::open(&visit, &BENTO, &token).await;
    assert_eq!(posted(&next.markup, "replaces"), None);
    // It was gone before this yes, so the yes did not end it.
    share(&visit, &BENTO, &token, "current").await;
    assert_eq!(replaced(http).await, [(older, newer)]);
}

#[tokio::test]
async fn a_removal_can_be_put_back_when_the_draft_failed() {
    let visit = Visit::start(Script::new(&[FIRST, SECOND])).await;
    let token = BENTO.token(visit.http()).await;
    share(&visit, &BENTO, &token, "current").await;
    let Asked { request, path, .. } = Asked::open(&visit, &BENTO, &token).await;
    let failed = record("share-failed-removal", visit.get(&path).await).await;
    assert!(failed.contains("could not write a draft that leaves out those preferences"));
    assert!(failed.contains(&format!("<li><span>{SECOND}</span><button")));

    let removal = posted(&failed, "put-back").unwrap();
    let press = format!("csrf={}&mode=current&put-back={removal}", csrf(&failed));
    // The person can press twice before the next page opens.
    let ready = page(visit.post(&path, &press).await, 200).await;
    assert_eq!(page(visit.post(&path, &press).await, 200).await, ready);
    assert_eq!(posted(&ready, "put-back"), None);
    assert!(!ready.contains("Left out of this answer and later updates"));
    assert!(ready.contains("name=\"mode\" value=\"current\" checked"));

    let shared = visit.post(&path, &yes(&ready, "keep=0&keep=1")).await;
    let newer = destination(shared, &request).await.1.unwrap();
    let read = visit.http().read_with_request(&newer, &token, &request);
    let text = read.await.expect(200).body["answer"]["text"].clone();
    assert_eq!(text, format!("{FIRST} {SECOND}"));
}
