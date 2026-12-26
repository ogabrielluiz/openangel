mod background;
mod clock;

use std::path::Path;

use tokio::sync::mpsc;

use crate::process::{LoggedAgent, Process, launch_logged, launch_unheard, refusal, spawn_with};

use super::{listener::completion, *};

struct Running {
    _process: Process,
    data: std::path::PathBuf,
    http: Http,
    cookie: String,
    logs: mpsc::UnboundedReceiver<String>,
}

impl Drop for Running {
    fn drop(&mut self) {
        crate::support::trace::history(&self.data);
    }
}

impl Running {
    async fn model(data: &Path, endpoint: &str, extra: &[&str]) -> Self {
        let mut args = vec![
            "--draft-endpoint",
            endpoint,
            "--draft-model",
            "fixture-model",
        ];
        args.extend(extra);
        Self::start(data, &args).await
    }

    async fn start(data: &Path, flags: &[&str]) -> Self {
        let LoggedAgent {
            process,
            http,
            lines,
            ..
        } = launch_logged(data, flags).await;
        let code = std::fs::read_to_string(data.join("sign-in-code")).unwrap();
        let cookie = signed_in_cookie(&http, code.trim()).await;
        Self {
            _process: process,
            data: data.to_owned(),
            http,
            cookie,
            logs: lines,
        }
    }

    async fn get(&self, path: &str) -> Response {
        within(
            self.http
                .page(Method::GET, path)
                .header(header::COOKIE, &self.cookie)
                .send(),
        )
        .await
        .unwrap()
    }

    async fn log(&mut self, id: &str, outcome: &str, details: &str) -> String {
        let log = within(self.logs.recv()).await.unwrap();
        let prefix = format!("draft {id} {outcome} ");
        let rest = log
            .strip_prefix(&prefix)
            .expect("unexpected draft log prefix");
        let (duration, message) = rest.split_once("s ").unwrap();
        let (seconds, tenth) = duration.split_once('.').unwrap();
        assert!(seconds.parse::<u64>().is_ok());
        assert!(tenth.len() == 1 && tenth.parse::<u8>().is_ok());
        assert_eq!(message, details);
        log
    }
}

#[tokio::test]
async fn failed_model_replies_have_only_the_closed_log_reasons() {
    let model = Listener::start().await;
    let data = scratch();
    let mut agent = Running::model(data.path(), &model.endpoint(), &[]).await;
    let token = BENTO.token(&agent.http).await;
    super::note(&agent.http).await;
    let long = "p".repeat(500);
    let redirect = format!("Location: {}chat/completions\r\n", model.endpoint());
    let cases = [
        (
            "500 Internal Server Error",
            "",
            "Private reply body".into(),
            "HTTP 500",
        ),
        (
            "307 Temporary Redirect",
            redirect.as_str(),
            "".into(),
            "redirected",
        ),
        (
            "200 OK",
            "",
            "Private reply body".into(),
            "not the asked shape",
        ),
        (
            "200 OK",
            "",
            completion("stop", r#"{"sentences":"Private reply body"}"#),
            "not the asked shape",
        ),
        (
            "200 OK",
            "",
            completion("stop", r#"{"sentences":[],"extra":"Private reply body"}"#),
            "not the asked shape",
        ),
        (
            "200 OK",
            "",
            completion("stop", r#"[["not an object"]]"#),
            "not the asked shape",
        ),
        (
            "200 OK",
            "",
            completion("length", r#"{"sentences":[]}"#),
            "ran out of tokens",
        ),
        (
            "200 OK",
            "",
            completion(
                "stop",
                r#"{"sentences":[{"text":"Bad\nline.","notes":[1]}]}"#,
            ),
            "outside the draft rules",
        ),
        (
            "200 OK",
            "",
            completion(
                "stop",
                r#"{"sentences":[{"text":"Bad\u200bline.","notes":[1]}]}"#,
            ),
            "outside the draft rules",
        ),
        (
            "200 OK",
            "",
            completion(
                "stop",
                &json!({"sentences":vec![json!({"text":FIRST,"notes":[1]}); 13]}).to_string(),
            ),
            "outside the draft rules",
        ),
        (
            "200 OK",
            "",
            completion(
                "stop",
                &json!({"sentences":([&long, &long].map(|text| json!({"text":text,"notes":[1]})))})
                    .to_string(),
            ),
            "outside the draft rules",
        ),
    ];
    for (status, headers, body, reason) in cases {
        let id = request(&agent.http, &token).await;
        let path = format!("{CONNECT}{id}");
        let (response, ()) = tokio::join!(agent.get(&path), async {
            model
                .accept()
                .await
                .send(status, headers, &body)
                .await
                .unwrap();
        });
        assert_failed(response).await;
        let log = agent
            .log(&id, "failed", &format!("0 sentences {reason}"))
            .await;
        assert!(!log.contains("Private reply body"));
        agent
            .http
            .decide(&id, json!({"decision":"doNotShare"}))
            .await
            .expect(200);
    }
    model.no_call().await;
}

async fn assert_failed(response: Response) {
    assert!(!response.headers().contains_key(header::REFRESH));
    let markup = page(response, 200).await;
    assert!(markup.contains("Your agent could not write a draft."));
    assert!(markup.contains(">Try again</button>"));
    assert!(!markup.contains("Private reply body"));
}

#[tokio::test]
async fn model_timeout_closes_the_connection_and_logs_the_failure() {
    let model = Listener::start().await;
    let data = scratch();
    let mut agent = Running::model(
        data.path(),
        &model.endpoint(),
        &["--draft-timeout-seconds", "1"],
    )
    .await;
    let token = BENTO.token(&agent.http).await;
    let id = request(&agent.http, &token).await;
    let path = format!("{CONNECT}{id}");
    let (response, mut call) = tokio::join!(agent.get(&path), model.accept());
    assert_eq!(response.headers()[header::REFRESH], OPENS_AGAIN);
    call.closed().await;
    agent.log(&id, "failed", "0 sentences timed out").await;
    assert_failed(agent.get(&path).await).await;
}

#[tokio::test]
async fn the_model_key_stays_off_pages_and_notes_appear_only_in_the_owners_preview() {
    let model = Listener::start().await;
    let data = scratch();
    let key_path = data.path().join("draft-key");
    let key = "fixture-only-bearer";
    std::fs::write(&key_path, format!(" {key}\r\n")).unwrap();
    let mut agent = Running::model(
        data.path(),
        &model.endpoint(),
        &[
            "--draft-key-file",
            key_path.to_str().unwrap(),
            "--draft-effort",
            "medium",
        ],
    )
    .await;
    let token = BENTO.token(&agent.http).await;
    let id = request(&agent.http, &token).await;
    let path = format!("{CONNECT}{id}");
    let (response, mut call) = tokio::join!(agent.get(&path), model.accept());
    assert_eq!(response.headers()[header::REFRESH], OPENS_AGAIN);
    let writing = page(response, 200).await;
    assert!(call.headers["authorization"] == format!("Bearer {key}"));
    assert_eq!(call.body["reasoning_effort"], "medium");
    assert!(
        call.body["messages"][1]["content"]
            .as_str()
            .unwrap()
            .contains(PRIVATE_NOTES[0])
    );
    call.reply(&[FIRST]).await;
    let log = agent.log(&id, "ready", "1 sentences").await;
    let ready = page(agent.get(&path).await, 200).await;
    assert!(ready.contains(FIRST));
    let signed_out = page(
        agent.http.page(Method::GET, &path).send().await.unwrap(),
        303,
    )
    .await;
    let source_choices = ready
        .split_once("<details class=\"sources\">")
        .unwrap()
        .1
        .split_once("</details>")
        .unwrap()
        .0;
    let company_preview = ready
        .split_once("class=\"panel panel--sends\"")
        .unwrap()
        .1
        .split_once("</section>")
        .unwrap()
        .0;
    for private in PRIVATE_NOTES {
        assert!(source_choices.contains(private));
        for output in [&writing, &log, &signed_out] {
            assert!(
                !output.contains(private),
                "a private note appeared outside the owner's ready preview"
            );
        }
        assert!(!company_preview.contains(private));
    }
    for output in [&writing, &log, &ready, &signed_out] {
        assert!(!output.contains(key));
    }
    assert!(!writing.contains(FIRST));
    assert!(!log.contains(FIRST));
    assert!(agent.logs.try_recv().is_err());
}

#[tokio::test]
async fn restarting_with_unfinished_work_starts_one_new_call() {
    let model = Listener::start().await;
    let data = scratch();
    let agent = Running::model(data.path(), &model.endpoint(), &[]).await;
    super::note(&agent.http).await;
    let token = BENTO.token(&agent.http).await;
    let id = request(&agent.http, &token).await;
    let path = format!("{CONNECT}{id}");
    let (response, mut call) = tokio::join!(agent.get(&path), model.accept());
    assert_eq!(response.headers()[header::REFRESH], OPENS_AGAIN);
    drop(agent);
    call.closed().await;
    let agent = Running::model(data.path(), &model.endpoint(), &[]).await;
    let (response, mut restarted) = tokio::join!(agent.get(&path), model.accept());
    assert_eq!(response.headers()[header::REFRESH], OPENS_AGAIN);
    restarted.reply(&[FIRST]).await;
    assert!(page(agent.get(&path).await, 200).await.contains(FIRST));
    model.no_call().await;
}

#[tokio::test]
async fn both_loopback_address_families_are_accepted() {
    for endpoint in ["http://127.0.0.1:1/v1", "http://[::1]:1/v1"] {
        let data = scratch();
        let _agent = Running::model(data.path(), endpoint, &[]).await;
    }
}

#[tokio::test]
async fn startup_refuses_draft_configuration_that_cannot_be_used() {
    let data = scratch();
    let empty = data.path().join("empty-key");
    let invalid = data.path().join("invalid-key");
    let missing = data.path().join("missing-key");
    std::fs::write(&empty, " \n").unwrap();
    std::fs::write(&invalid, "first\nsecond").unwrap();
    for endpoint in [
        " http://127.0.0.1/v1",
        "https://127.0.0.1/v1",
        "http://localhost/v1",
        "http://192.0.2.1/v1",
        "http://user@127.0.0.1/v1",
        "http://@127.0.0.1/v1",
        "http://user:pass@127.0.0.1/v1",
        "http://127.0.0.1/v1?q=1",
        "http://127.0.0.1/v1#part",
    ] {
        let args = [
            "--draft-endpoint",
            endpoint,
            "--draft-model",
            "fixture-model",
        ];
        let (status, log) = refusal(spawn_with(data.path(), &args)).await;
        assert!(!status.success());
        assert!(log.contains("because your notes go there"));
    }
    let endpoint = ["--draft-endpoint", "http://127.0.0.1/v1"];
    let model = ["--draft-model", "fixture-model"];
    for (flags, expected) in [
        (endpoint.to_vec(), "--draft-model"),
        (
            [&endpoint[..], &model, &["--draft-file", "absent"]].concat(),
            "--draft-file",
        ),
        (
            [&endpoint[..], &model, &["--draft-effort", "unknown"]].concat(),
            "--draft-effort",
        ),
        (
            [&endpoint[..], &model, &["--draft-timeout-seconds", "0"]].concat(),
            "--draft-timeout-seconds",
        ),
    ] {
        let (status, log) = refusal(spawn_with(data.path(), &flags)).await;
        assert!(!status.success());
        assert!(log.contains(expected));
    }
    for key in [&empty, &invalid, &missing] {
        let key = key.to_str().unwrap();
        let flags = [&endpoint[..], &model, &["--draft-key-file", key]].concat();
        let (status, log) = refusal(spawn_with(data.path(), &flags)).await;
        assert!(!status.success());
        assert!(log.contains(key));
        assert!(!log.contains("first") && !log.contains("second"));
    }
    assert!(!data.path().join("openangel.sqlite").exists());
}

#[tokio::test]
async fn the_file_drafter_is_ready_on_the_first_get() {
    let data = scratch();
    let draft = data.path().join("sentences");
    std::fs::write(&draft, format!("{FIRST}\n{SECOND}\n")).unwrap();
    let agent = Running::start(data.path(), &["--draft-file", draft.to_str().unwrap()]).await;
    let token = BENTO.token(&agent.http).await;
    let path = format!("{CONNECT}{}", request(&agent.http, &token).await);
    let response = agent.get(&path).await;
    assert!(!response.headers().contains_key(header::REFRESH));
    assert!(page(response, 200).await.contains(SECOND));
}

#[tokio::test]
async fn a_draft_arrives_when_the_log_line_cannot_be_written() {
    let model = Listener::start().await;
    let data = scratch();
    let endpoint = model.endpoint();
    let flags = [
        "--draft-endpoint",
        endpoint.as_str(),
        "--draft-model",
        "fixture-model",
    ];
    let (_process, http, code) = launch_unheard(data.path(), &flags).await;
    let cookie = signed_in_cookie(&http, &code).await;
    super::note(&http).await;
    let token = BENTO.token(&http).await;
    let path = format!("{CONNECT}{}", request(&http, &token).await);
    let get = || async {
        within(
            http.page(Method::GET, &path)
                .header(header::COOKIE, &cookie)
                .send(),
        )
        .await
        .unwrap()
    };
    let (response, mut call) = tokio::join!(get(), model.accept());
    assert_eq!(response.headers()[header::REFRESH], OPENS_AGAIN);
    call.reply(&[FIRST]).await;
    let mut markup = String::new();
    for _ in 0..4 {
        let response = get().await;
        let waiting = response.headers().contains_key(header::REFRESH);
        markup = page(response, 200).await;
        if !waiting {
            break;
        }
    }
    assert!(
        markup.contains(FIRST),
        "the page stayed on the writing state"
    );
}

#[tokio::test]
async fn a_reply_over_one_mebibyte_is_not_read_to_its_end() {
    let model = Listener::start().await;
    let data = scratch();
    let mut agent = Running::model(data.path(), &model.endpoint(), &[]).await;
    let token = BENTO.token(&agent.http).await;
    let id = request(&agent.http, &token).await;
    let path = format!("{CONNECT}{id}");
    let sentence = "x".repeat(2 * 1024 * 1024);
    let huge = completion("stop", &json!({"sentences": [sentence]}).to_string());
    tokio::join!(agent.get(&path), async {
        let _ = model.accept().await.send("200 OK", "", &huge).await;
    });
    agent
        .log(&id, "failed", "0 sentences not the asked shape")
        .await;
    assert_failed(agent.get(&path).await).await;
}
