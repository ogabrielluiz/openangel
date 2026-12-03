use std::{fs, path::PathBuf};

use chrono::{TimeDelta, Utc};

use super::*;
use crate::browser::model::listener::Call;

const HOUR: i64 = 3600;
const YEAR: &str = "31536000";
const LATER: &str = "These days I prefer soup for lunch.";

struct Offset(PathBuf);

impl Offset {
    fn new(data: &Path) -> Self {
        Self(data.join("clock-offset"))
    }

    fn flags(&self) -> [&str; 2] {
        ["--clock-offset-file", self.0.to_str().unwrap()]
    }

    fn replace(&self, value: &str) {
        let next = self.0.with_extension("next");
        fs::write(&next, value).unwrap();
        fs::rename(next, &self.0).unwrap();
    }
}

async fn ask(http: &Http, token: &str) -> Value {
    http.ask(Some(token), BENTO.ask_body(Terms::new(HOUR, HOUR)))
        .await
        .expect(201)
        .body
}

async fn token(http: &Http, secret: &str) -> String {
    field(
        &http.token(BENTO.id, secret).await.expect(200).body,
        "access_token",
    )
}

#[tokio::test]
async fn each_request_reads_the_file_and_only_the_flag_enables_it() {
    let data = scratch();
    let offset = Offset::new(data.path());
    let agent = Running::start(data.path(), &offset.flags()).await;
    let secret = BENTO.register(&agent.http).await;
    let cases = [
        ("3600", HOUR),
        ("+3600", HOUR),
        ("-3600", -HOUR),
        ("3600\n", HOUR),
        ("0", 0),
        ("soon", 0),
        ("", 0),
        ("\u{feff}3600", HOUR),
        ("99999999999", 0),
        (&"1".repeat(40), 0),
    ];
    assert_decision_time(&agent.http, &secret, 0).await;
    for (value, seconds) in cases {
        offset.replace(value);
        assert_decision_time(&agent.http, &secret, seconds).await;
    }
    fs::remove_file(&offset.0).unwrap();
    fs::create_dir(&offset.0).unwrap();
    assert_decision_time(&agent.http, &secret, 0).await;
    fs::remove_dir(&offset.0).unwrap();
    drop(agent);

    offset.replace(YEAR);
    let agent = Running::start(data.path(), &[]).await;
    assert_decision_time(&agent.http, &secret, 0).await;
}

async fn assert_decision_time(http: &Http, secret: &str, seconds: i64) {
    let shift = TimeDelta::seconds(seconds) + TimeDelta::minutes(15);
    let token = token(http, secret).await;
    let before = Utc::now() + shift - TimeDelta::milliseconds(1);
    let asked = ask(http, &token).await;
    let after = Utc::now() + shift;
    assert!((before..=after).contains(&time(&asked["decideBy"])));
    http.decide(&field(&asked, "request"), json!({"decision":"doNotShare"}))
        .await
        .expect(200);
}

#[tokio::test]
async fn sessions_and_tokens_can_return_but_requests_and_sharing_stay_ended() {
    let data = scratch();
    let offset = Offset::new(data.path());
    offset.replace("0");
    let agent = Running::start(data.path(), &offset.flags()).await;
    let http = &agent.http;
    let original_token = BENTO.token(http).await;
    let shared = BENTO
        .connect(
            http,
            &original_token,
            Terms::new(HOUR, HOUR),
            Sharing::ShareOnce,
        )
        .await;
    let path = format!("/permissions/{}", shared.id);
    let request = field(&ask(http, &original_token).await, "request");
    let request_path = format!("/owner/requests/{request}");
    let unread = field(&ask(http, &original_token).await, "request");
    let unread_id = permission_from(&destination(
        http.decide(&unread, BENTO.share(Sharing::ShareOnce)).await,
    ));
    assert!(
        page(agent.get(&path).await, 200)
            .await
            .contains("Shared once until")
    );
    http.owner(Method::GET, &request_path, Value::Null)
        .await
        .expect(200);

    offset.replace("43201");
    assert_eq!(agent.get(&path).await.status(), 303);
    http.read_received(&shared.id, &original_token, 1)
        .await
        .expect(401);
    http.owner(Method::GET, &request_path, Value::Null)
        .await
        .expect(404);

    offset.replace("0");
    assert!(page(agent.get(&path).await, 200).await.contains("Ended on"));
    assert_eq!(
        http.read_received(&shared.id, &original_token, 1)
            .await
            .expect(200)
            .body["status"],
        "expired"
    );
    http.owner(Method::GET, &request_path, Value::Null)
        .await
        .expect(404);
    http.read_with_request(&unread_id, &original_token, &unread)
        .await
        .expect(404);
}

#[tokio::test]
async fn the_expiration_wait_follows_an_offset_change_without_a_request() {
    let data = scratch();
    let offset = Offset::new(data.path());
    offset.replace("0");
    let agent = Running::start(data.path(), &offset.flags()).await;
    let token = BENTO.token(&agent.http).await;
    let share = BENTO
        .connect(
            &agent.http,
            &token,
            Terms::new(HOUR, HOUR),
            Sharing::ShareOnce,
        )
        .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    offset.replace("3601");
    let read_db = rusqlite::Connection::open(data.path().join("openangel.sqlite")).unwrap();
    within(async {
        loop {
            let ended: bool = read_db
                .query_row(
                    "SELECT expiry_recorded IS NOT NULL FROM permissions WHERE id = ?1",
                    [&share.id],
                    |row| row.get(0),
                )
                .unwrap();
            if ended {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    offset.replace("0");
    assert!(
        page(agent.get(&format!("/permissions/{}", share.id)).await, 200)
            .await
            .contains("Ended on")
    );
}

struct Current {
    agent: Running,
    id: String,
    token: String,
}

impl Current {
    async fn start(data: &Path, model: &Listener, offset: &Offset, removed: bool) -> Self {
        let mut agent = Running::model(data, &model.endpoint(), &offset.flags()).await;
        let secret = BENTO.register(&agent.http).await;
        let token = token(&agent.http, &secret).await;
        let request = field(&ask(&agent.http, &token).await, "request");
        let path = format!("{CONNECT}{request}");
        let (response, ()) = tokio::join!(agent.get(&path), async {
            send(
                &mut model.accept().await,
                json!({"sentences":[
                    {"text":FIRST,"notes":[1]},
                    {"text":SECOND,"notes":[2]}
                ]}),
            )
            .await;
        });
        let markup = page(response, 200).await;
        agent.log(&request, "ready", "2 sentences").await;
        let keep = if removed { "keep=0" } else { "keep=0&keep=1" };
        let response = agent
            .http
            .page(Method::POST, &path)
            .header(header::COOKIE, &agent.cookie)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(format!(
                "{}&decision=share&mode=current&{keep}",
                checked_preview(&markup)
            ))
            .send()
            .await
            .unwrap();
        let id = response.headers()[header::REFRESH]
            .to_str()
            .unwrap()
            .split_once("&permission=")
            .unwrap()
            .1
            .to_owned();
        agent
            .http
            .read_with_request(&id, &token, &request)
            .await
            .expect(200);
        agent.http.read_received(&id, &token, 1).await.expect(200);
        agent
            .http
            .owner(Method::POST, "/owner/notes", json!({"text":LATER}))
            .await
            .expect(201);
        Self { agent, id, token }
    }

    async fn versions(&self) -> Vec<Value> {
        self.agent
            .http
            .owner(
                Method::GET,
                &format!("/owner/answers/{}", self.id),
                Value::Null,
            )
            .await
            .expect(200)
            .body["versions"]
            .as_array()
            .unwrap()
            .clone()
    }

    async fn published(&self) -> Value {
        within(async {
            loop {
                if let Some(version) = self.versions().await.get(1) {
                    assert_eq!(version["text"], LATER);
                    return version.clone();
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
    }
}

async fn send(call: &mut Call, body: Value) {
    call.send("200 OK", "", &completion("stop", &body.to_string()))
        .await
        .unwrap();
}

async fn write_later(call: &mut Call) {
    send(call, json!({"sentences":[{"text":LATER,"notes":[3]}]})).await;
}

#[tokio::test]
async fn a_waiting_version_follows_the_file_and_a_year_jump_leaves_the_call_running() {
    let data = scratch();
    let offset = Offset::new(data.path());
    offset.replace("0");
    let model = Listener::start().await;
    let current = Current::start(data.path(), &model, &offset, false).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    model.no_call().await;
    offset.replace("3600");
    let mut call = model.accept().await;
    offset.replace(YEAR);
    write_later(&mut call).await;
    let at = time(&current.published().await["effectiveAt"]);
    assert!((at - Utc::now() - TimeDelta::days(365)).abs() < TimeDelta::seconds(2));
    offset.replace("0");
    let http = &current.agent.http;
    let read = http
        .read_received(&current.id, &current.token, 1)
        .await
        .expect(200);
    assert_eq!(read.body["answer"]["version"], 2);
    let history = http.history().await;
    let version = &history[history.len() - 2];
    let read = history.last().unwrap();
    assert_eq!(version["kind"], "version");
    assert_eq!(read["kind"], "read");
    assert_eq!(time(&version["at"]), at);
    assert!(time(&read["at"]) < at);
    model.no_call().await;
}

#[tokio::test]
async fn the_retry_wait_follows_the_file() {
    let data = scratch();
    let offset = Offset::new(data.path());
    offset.replace("0");
    let model = Listener::start().await;
    let mut current = Current::start(data.path(), &model, &offset, false).await;
    offset.replace("3600");
    model
        .accept()
        .await
        .send("500 Internal Server Error", "", "")
        .await
        .unwrap();
    current
        .agent
        .log(&current.id, "failed", "0 sentences HTTP 500")
        .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    offset.replace("4190");
    model.no_call().await;
    offset.replace("4201");
    write_later(&mut model.accept().await).await;
    current.published().await;
}

#[tokio::test]
async fn a_move_back_during_a_call_discards_the_result_and_waits_until_due_again() {
    for (removed, during_check) in [(false, false), (true, false), (true, true)] {
        let data = scratch();
        let offset = Offset::new(data.path());
        offset.replace("0");
        let model = Listener::start().await;
        let current = Current::start(data.path(), &model, &offset, removed).await;
        offset.replace("3601");
        let mut call = model.accept().await;
        if during_check {
            write_later(&mut call).await;
            call = model.accept().await;
        }
        offset.replace("0");
        if during_check {
            send(
                &mut call,
                json!({"verdicts":[{"sentence":1,"tells":false}]}),
            )
            .await;
        } else {
            write_later(&mut call).await;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
        model.no_call().await;
        assert_eq!(current.versions().await.len(), 1);
        offset.replace("3602");
        write_later(&mut model.accept().await).await;
        if removed {
            send(
                &mut model.accept().await,
                json!({"verdicts":[{"sentence":1,"tells":false}]}),
            )
            .await;
        }
        current.published().await;
    }
}
