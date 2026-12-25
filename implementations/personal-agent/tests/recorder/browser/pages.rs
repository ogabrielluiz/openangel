use std::{fs, path::PathBuf};

use chrono::TimeDelta;
use serde_json::Value;
use tokio::sync::oneshot;

use super::*;

/// What `iss` says in each recorded page. The port of the real one differs on each run.
const AGENT: &str = "http://127.0.0.1:50000";

pub(super) async fn record(name: &str, response: Response) -> String {
    let agent = in_query(&response.url().origin().ascii_serialization());
    let mut headers: Vec<_> = response
        .headers()
        .iter()
        // Hyper supplies this from the wall clock, outside the agent.
        .filter(|(name, _)| *name != header::DATE)
        .map(|(name, value)| (name.as_str(), value.to_str().unwrap()))
        .collect();
    headers.sort_unstable();
    let mut bytes = format!("{}\n", response.status().as_u16()).into_bytes();
    for (name, value) in headers {
        bytes.extend_from_slice(format!("{name}: {value}\n").as_bytes());
    }
    bytes.push(b'\n');
    let body = response.bytes().await.unwrap();
    bytes.extend_from_slice(&body);
    let recorded = String::from_utf8(bytes)
        .unwrap()
        .replace(&agent, &in_query(AGENT));

    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/recorder/browser/pages")
        .join(format!("{name}.http"));
    if std::env::var("OPENANGEL_RECORD").as_deref() == Ok("1") {
        fs::write(&path, recorded).unwrap();
    } else {
        assert_eq!(
            recorded,
            fs::read_to_string(&path).unwrap(),
            "{}",
            path.display()
        );
    }
    String::from_utf8(body.to_vec()).unwrap()
}

struct HeldDraft(std::sync::Mutex<Option<oneshot::Receiver<()>>>);

impl Drafter for HeldDraft {
    fn draft(&self, _: &str, _: &str, _: &[DraftNote]) -> DraftFuture<'_> {
        let release = self.0.lock().unwrap().take();
        Box::pin(async {
            if let Some(release) = release {
                release.await.unwrap();
            }
            Err(openangel_agent::ports::DraftFailure::Unreachable)
        })
    }
}

#[tokio::test]
async fn browser_responses_match_start() {
    let visit = Visit::start(Script::new(&[FIRST, SECOND])).await;
    let http = visit.http();
    let token = BENTO.token(http).await;
    let id = request(http, &token).await;
    let path = format!("{CONNECT}{id}");
    let redirect = http.page(Method::GET, &path).send().await.unwrap();
    let login = redirect.headers()[header::LOCATION]
        .to_str()
        .unwrap()
        .to_owned();
    record("redirect-to-sign-in", redirect).await;
    record("sign-in", visit.get(&login).await).await;
    record("wrong-code", sign_in(&visit.server, "wrong", &path).await).await;
    record("stylesheet", visit.get("/screen.css").await).await;
    record(
        "wrong-host",
        http.page(Method::GET, "/")
            .header(header::HOST, "other.example")
            .send()
            .await
            .unwrap(),
    )
    .await;
    record("home-empty", visit.get("/").await).await;
    let ready = record("share-ready", visit.get(&path).await).await;
    let csrf = csrf(&ready);
    let checked = checked_preview(&ready);
    record(
        "share-edited",
        visit
            .post(
                &path,
                &format!("{checked}&decision=look&mode=current&keep=1"),
            )
            .await,
    )
    .await;
    record(
        "share-unseen",
        visit
            .post(
                &path,
                &format!("{checked}&decision=look&{UNSEEN}&keep=0&keep=1"),
            )
            .await,
    )
    .await;
    record(
        "share-unselected",
        visit
            .post(&path, &format!("{checked}&decision=share&mode=once"))
            .await,
    )
    .await;
    record(
        "share-no-mode",
        visit
            .post(&path, &format!("{checked}&decision=look&keep=0"))
            .await,
    )
    .await;
    record("refused", visit.post(&path, "csrf=wrong").await).await;
    record("request-missing", visit.get(&format!("{CONNECT}bad")).await).await;
    record("permission-missing", visit.get("/permissions/bad").await).await;
    record(
        "stop-missing",
        visit
            .post("/permissions/p_other/stop", &format!("csrf={csrf}"))
            .await,
    )
    .await;
    let decline = request(http, &token).await;
    record(
        "back-decline",
        visit
            .post(
                &format!("{CONNECT}{decline}"),
                &format!("csrf={csrf}&decision=none"),
            )
            .await,
    )
    .await;
    record(
        "request-decided",
        visit.get(&format!("{CONNECT}{decline}")).await,
    )
    .await;

    let mut paths = Vec::new();
    for mode in ["current", "once"] {
        let (token, id, path, checked) = if mode == "current" {
            (token.clone(), id.clone(), path.clone(), checked.clone())
        } else {
            let token = TIFFIN.token(http).await;
            let id = TIFFIN.request(http, &token).await;
            let path = format!("{CONNECT}{id}");
            let markup = page(visit.get(&path).await, 200).await;
            (token, id, path, checked_preview(&markup))
        };
        let reply = visit
            .post(
                &path,
                &format!("{checked}&decision=share&mode={mode}&keep=0"),
            )
            .await;
        let destination = reply.headers()[header::REFRESH].to_str().unwrap();
        let permission = destination.split_once("&permission=").unwrap().1.to_owned();
        record(&format!("back-{mode}"), reply).await;
        let path = format!("/permissions/{permission}");
        record(&format!("{mode}-unread"), visit.get(&path).await).await;
        http.read_with_request(&permission, &token, &id)
            .await
            .expect(200);
        record(&format!("{mode}-read"), visit.get(&path).await).await;
        http.owner(
            Method::DELETE,
            &format!("/owner/answers/{permission}"),
            Value::Null,
        )
        .await
        .expect(204);
        http.read_received(&permission, &token, 1).await.expect(200);
        record(&format!("{mode}-set-aside"), visit.get(&path).await).await;
        paths.push(path);
    }
    let [current, once] = paths.as_slice() else {
        unreachable!()
    };
    record("home-active", visit.get("/").await).await;
    record("home-note-refused", notes::keep(&visit, csrf, "   ").await).await;
    record(
        "stop",
        visit
            .post(&format!("{current}/stop"), &format!("csrf={csrf}"))
            .await,
    )
    .await;
    record("current-stopped", visit.get(current).await).await;
    visit.server.clock.advance(TimeDelta::minutes(1));
    record("once-ended", visit.get(once).await).await;
    record("home-inactive", visit.get("/").await).await;
    record(
        "sign-out",
        visit.post("/sign-out", &format!("csrf={csrf}")).await,
    )
    .await;
    record("signed-out", visit.get("/").await).await;
    record(
        "signed-in",
        sign_in(&visit.server, &code(&visit.server), "/").await,
    )
    .await;

    let empty = Visit::start(Script::new(&[])).await;
    let token = BENTO.token(empty.http()).await;
    let path = format!("{CONNECT}{}", request(empty.http(), &token).await);
    record("share-empty", empty.get(&path).await).await;

    let (release, held) = oneshot::channel();
    let visit = Visit::start(Arc::new(HeldDraft(std::sync::Mutex::new(Some(held))))).await;
    let token = BENTO.token(visit.http()).await;
    let path = format!("{CONNECT}{}", request(visit.http(), &token).await);
    record("share-writing", visit.get(&path).await).await;
    release.send(()).unwrap();
    record("share-failed", visit.get(&path).await).await;
}
