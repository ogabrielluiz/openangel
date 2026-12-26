mod fixture;
pub(crate) mod trace;
pub use fixture::*;

use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use chrono::{DateTime, TimeDelta, Utc};
use openangel_agent::{
    Agent, DEFAULT_CALL_SECONDS, TestActions,
    ports::{Checker, Clock, Drafter, FixedDrafter, IdSource},
};
use reqwest::{Client, Method};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::{
    net::TcpListener,
    sync::{oneshot, watch},
    task::JoinHandle,
};

pub const PRIVATE_NOTES: [&str; 2] = [
    "I often get curry with coworkers on Fridays.",
    "I crave improbable cobalt confetti dumplings",
];

#[derive(Default)]
pub struct SeededIds(AtomicU64);

impl IdSource for SeededIds {
    fn opaque(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.0.fetch_add(1, Ordering::Relaxed).to_be_bytes())
    }
}

pub struct ManualClock(watch::Sender<DateTime<Utc>>);

impl ManualClock {
    pub fn new() -> Self {
        Self(watch::Sender::new("2026-12-01T12:00:00Z".parse().unwrap()))
    }

    pub fn advance(&self, delta: TimeDelta) {
        self.0.send_modify(|now| *now += delta);
    }
}

impl Clock for ManualClock {
    fn now(&self) -> DateTime<Utc> {
        *self.0.borrow()
    }

    fn wait_until(
        &self,
        due: DateTime<Utc>,
    ) -> std::pin::Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(async move {
            self.0
                .subscribe()
                .wait_for(|now| *now >= due)
                .await
                .unwrap();
        })
    }
}

pub struct Server {
    pub data: TempDir,
    pub clock: Arc<ManualClock>,
    pub http: Http,
    task: JoinHandle<()>,
    shutdown: Option<oneshot::Sender<()>>,
    ids: Arc<SeededIds>,
    test_actions: bool,
}

impl Server {
    pub async fn start() -> Self {
        Self::start_server(
            Arc::new(FixedDrafter::default()),
            Duration::from_secs(DEFAULT_CALL_SECONDS),
        )
        .await
    }

    pub async fn start_browser(drafter: Arc<dyn Drafter>) -> Self {
        Self::start_with(
            drafter,
            None,
            Duration::from_secs(DEFAULT_CALL_SECONDS),
            false,
        )
        .await
    }

    pub async fn start_server(drafter: Arc<dyn Drafter>, limit: Duration) -> Self {
        Self::start_checked(drafter, None, limit).await
    }

    pub async fn start_checked(
        drafter: Arc<dyn Drafter>,
        checker: Option<Arc<dyn Checker>>,
        limit: Duration,
    ) -> Self {
        Self::start_with(drafter, checker, limit, true).await
    }

    async fn start_with(
        drafter: Arc<dyn Drafter>,
        checker: Option<Arc<dyn Checker>>,
        limit: Duration,
        test_actions: bool,
    ) -> Self {
        let server = Self::start_without_notes(drafter, checker, limit, test_actions).await;
        seed_private_notes(&server.http).await;
        server
    }

    pub async fn start_without_notes(
        drafter: Arc<dyn Drafter>,
        checker: Option<Arc<dyn Checker>>,
        limit: Duration,
        test_actions: bool,
    ) -> Self {
        let data = scratch();
        let clock = Arc::new(ManualClock::new());
        let ids = Arc::new(SeededIds::default());
        let (http, task, shutdown) =
            Self::serve(&data, &clock, &ids, drafter, checker, limit, test_actions).await;
        Self {
            data,
            clock,
            task,
            shutdown: Some(shutdown),
            http,
            ids,
            test_actions,
        }
    }

    pub async fn restart(&mut self, drafter: Arc<dyn Drafter>, checker: Option<Arc<dyn Checker>>) {
        self.stop().await;
        self.start_again(drafter, checker).await;
    }

    pub fn store_path(&self) -> std::path::PathBuf {
        self.data.path().join("openangel.sqlite")
    }

    pub fn copy_store(&self) -> Vec<u8> {
        let path = self.store_path();
        let mut store = rusqlite::Connection::open(&path).unwrap();
        // The agent cannot write to the file while this transaction reads it.
        let reading = store.transaction().unwrap();
        reading
            .query_row("SELECT count(*) FROM requests", [], |_| Ok(()))
            .unwrap();
        std::fs::read(path).unwrap()
    }

    /// From here on the store refuses to commit a change that adds to the history or updates
    /// `known_record`. A decision updates it, and the record has the decision by then.
    pub fn stop_saving(&self) {
        let store = rusqlite::Connection::open(self.store_path()).unwrap();
        // `known_record` changes last. The first trigger also stops a store that is saved before the
        // record, when `known_record` has not changed yet.
        store
            .execute_batch(
                "CREATE TABLE refusal (
                     client TEXT REFERENCES clients(id) DEFERRABLE INITIALLY DEFERRED);
                 CREATE TRIGGER refuse_early AFTER INSERT ON history
                 BEGIN INSERT INTO refusal VALUES ('nobody'); END;
                 CREATE TRIGGER refuse AFTER UPDATE ON known_record
                 BEGIN INSERT INTO refusal VALUES ('nobody'); END;",
            )
            .unwrap();
    }

    pub fn save_again(&self) {
        let store = rusqlite::Connection::open(self.store_path()).unwrap();
        store
            .execute_batch("DROP TRIGGER refuse_early; DROP TRIGGER refuse; DROP TABLE refusal;")
            .unwrap();
    }

    /// Puts an older copy of the store in place and starts again. The record stays as it is.
    pub async fn restore(&mut self, copy: &[u8]) {
        self.restore_with(copy, Arc::new(FixedDrafter::default()), None)
            .await;
    }

    pub async fn restore_with(
        &mut self,
        copy: &[u8],
        drafter: Arc<dyn Drafter>,
        checker: Option<Arc<dyn Checker>>,
    ) {
        self.stop().await;
        std::fs::write(self.store_path(), copy).unwrap();
        self.start_again(drafter, checker).await;
    }

    pub async fn stop(&mut self) {
        self.shutdown.take().unwrap().send(()).unwrap();
        (&mut self.task).await.unwrap();
        // Work that is still running can hold the directory a moment longer.
        let lock = std::fs::File::open(self.data.path().join("lock")).unwrap();
        tokio::time::timeout(Duration::from_secs(5), async {
            while lock.try_lock().is_err() {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .expect("the agent kept its data directory after it stopped");
    }

    pub async fn start_again(
        &mut self,
        drafter: Arc<dyn Drafter>,
        checker: Option<Arc<dyn Checker>>,
    ) {
        let (http, task, shutdown) = Self::serve(
            &self.data,
            &self.clock,
            &self.ids,
            drafter,
            checker,
            Duration::from_secs(DEFAULT_CALL_SECONDS),
            self.test_actions,
        )
        .await;
        self.http = http;
        self.task = task;
        self.shutdown = Some(shutdown);
    }

    async fn serve(
        data: &TempDir,
        clock: &Arc<ManualClock>,
        ids: &Arc<SeededIds>,
        drafter: Arc<dyn Drafter>,
        checker: Option<Arc<dyn Checker>>,
        limit: Duration,
        test_actions: bool,
    ) -> (Http, JoinHandle<()>, oneshot::Sender<()>) {
        let agent = Agent::open_with_checker(
            data.path(),
            None,
            clock.clone(),
            ids.clone(),
            drafter,
            checker,
            limit,
        )
        .unwrap();
        let owner = std::fs::read_to_string(Agent::owner_token_path(data.path())).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let http = Http::new(
            format!("http://{}", listener.local_addr().unwrap()),
            owner.trim().to_owned(),
        );
        let origin = http.base.parse().unwrap();
        let actions = if test_actions {
            TestActions::for_origin(&origin).unwrap()
        } else {
            TestActions::default()
        };
        let router = agent.router_with_test_actions(&origin, "UTC".parse().unwrap(), actions);
        let (shutdown, stop) = oneshot::channel();
        let task = tokio::spawn(async move {
            let server = axum::serve(listener, router).with_graceful_shutdown(async {
                let _ = stop.await;
            });
            tokio::select! {
                result = server => result.unwrap(),
                result = agent.run() => result.unwrap(),
            }
        });
        (http, task, shutdown)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
        trace::history(self.data.path());
    }
}

pub struct Http {
    pub(super) base: String,
    owner: String,
    client: Client,
}

pub struct Exchange {
    pub request: Value,
    pub response: Value,
    pub body: Value,
    pub status: u16,
    pub raw: String,
}

impl Exchange {
    #[track_caller]
    pub fn expect(self, expected: u16) -> Self {
        assert_eq!(self.status, expected, "{}", self.response);
        self
    }

    #[track_caller]
    pub fn problem(self, status: u16) -> Self {
        let result = self.expect(status);
        assert_eq!(
            result.response["headers"]["content-type"],
            "application/problem+json"
        );
        assert_eq!(result.response["headers"]["cache-control"], "no-store");
        assert_eq!(result.body["status"], status);
        assert_eq!(result.body.as_object().unwrap().len(), 4);
        result
    }

    #[track_caller]
    pub fn token_error(self, status: u16, code: &str) -> Self {
        let result = self.expect(status);
        assert_eq!(result.body, json!({"error": code}));
        assert_eq!(
            result.response["headers"]["content-type"],
            "application/json"
        );
        if status == 401 {
            assert_eq!(
                result.response["headers"]["www-authenticate"],
                "Basic realm=\"openangel\""
            );
        }
        result
    }
}

impl Http {
    pub fn new(base: String, owner: String) -> Self {
        trace::record("started", &Value::Null);
        Self {
            base,
            owner,
            client: Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .no_proxy()
                .timeout(Duration::from_secs(5))
                .build()
                .unwrap(),
        }
    }

    pub fn page(&self, method: Method, path: &str) -> reqwest::RequestBuilder {
        self.client.request(method, format!("{}{path}", self.base))
    }

    pub async fn send(
        &self,
        method: Method,
        path: &str,
        auth: Option<&str>,
        body: Value,
    ) -> Exchange {
        let content_type = if path == "/openangel/token" {
            "application/x-www-form-urlencoded"
        } else {
            "application/json"
        };
        self.send_typed(method, path, auth, body, content_type)
            .await
    }

    pub async fn send_typed(
        &self,
        method: Method,
        path: &str,
        auth: Option<&str>,
        body: Value,
        content_type: &str,
    ) -> Exchange {
        let mut request = self
            .client
            .request(method.clone(), format!("{}{path}", self.base));
        if let Some(auth) = auth {
            request = request.header("authorization", auth);
        }
        match &body {
            Value::Null => {}
            Value::String(raw) => {
                request = request
                    .header("content-type", content_type)
                    .body(raw.clone());
            }
            value => request = request.json(value),
        }
        let request = request.build().unwrap();
        let request_object = json!({
            "method": method.as_str(), "path": path, "headers": headers(request.headers(), &[]), "body": body,
        });
        let response = self.client.execute(request).await.unwrap();
        let status = response.status().as_u16();
        let is_owner = auth.and_then(|s| s.strip_prefix("Bearer ")) == Some(self.owner.as_str());
        if !is_owner {
            for value in response.headers().values() {
                assert_no_private_notes(value.as_bytes(), "company response headers");
            }
        }
        let recorded_headers = headers(response.headers(), &["date", "content-length"]);
        let raw = response.text().await.unwrap();
        if !is_owner {
            assert_no_private_notes(raw.as_bytes(), "company response body");
        }
        let body = if raw.is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&raw).unwrap()
        };
        if method == Method::GET && path.starts_with("/openangel/permissions/") {
            trace::company_read(status, &body);
        }
        let response = json!({"status": status, "headers": recorded_headers, "body": body});
        Exchange {
            request: request_object,
            response,
            body,
            status,
            raw,
        }
    }

    pub async fn owner(&self, method: Method, path: &str, body: Value) -> Exchange {
        self.send(method, path, Some(&bearer(&self.owner)), body)
            .await
    }

    pub async fn token(&self, id: &str, secret: &str) -> Exchange {
        self.send(
            Method::POST,
            "/openangel/token",
            Some(&basic(id, secret)),
            json!("grant_type=client_credentials"),
        )
        .await
    }

    pub async fn read(&self, id: &str, token: Option<&str>) -> Exchange {
        let auth = token.map(bearer);
        self.send(
            Method::GET,
            &format!("/openangel/permissions/{id}"),
            auth.as_deref(),
            Value::Null,
        )
        .await
    }
}

pub fn scratch() -> TempDir {
    tempfile::tempdir_in(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target")).unwrap()
}

fn headers(map: &reqwest::header::HeaderMap, exclude: &[&str]) -> BTreeMap<String, String> {
    map.iter()
        .filter(|(name, _)| !exclude.contains(&name.as_str()))
        .map(|(name, value)| (name.to_string(), value.to_str().unwrap().to_owned()))
        .collect()
}

pub(super) async fn seed_private_notes(http: &Http) {
    let notes = http
        .owner(Method::GET, "/owner/notes", Value::Null)
        .await
        .expect(200)
        .body;
    let notes = notes["notes"].as_array().expect("owner notes list");
    for text in PRIVATE_NOTES {
        if notes.iter().any(|note| note["text"] == text) {
            continue;
        }
        let added = http
            .owner(Method::POST, "/owner/notes", json!({"text": text}))
            .await
            .expect(201);
        assert_eq!(added.body["text"], text);
    }
}

#[track_caller]
pub fn assert_no_private_notes(bytes: &[u8], location: &str) {
    for (index, text) in PRIVATE_NOTES.iter().enumerate() {
        assert!(
            !bytes
                .windows(text.len())
                .any(|part| part == text.as_bytes()),
            "seeded private note {} leaked in {location}",
            index + 1,
        );
    }
}

pub fn bearer(token: &str) -> String {
    format!("Bearer {token}")
}

pub fn basic(id: &str, secret: &str) -> String {
    let encode = |value: &str| serde_urlencoded::to_string([("", value)]).unwrap()[1..].to_owned();
    format!(
        "Basic {}",
        STANDARD.encode(format!("{}:{}", encode(id), encode(secret)))
    )
}

pub fn field(object: &Value, key: &str) -> String {
    object[key].as_str().unwrap().to_owned()
}

pub fn time(value: &Value) -> DateTime<Utc> {
    value.as_str().unwrap().parse().unwrap()
}

pub async fn request(http: &Http, token: &str) -> String {
    BENTO.request(http, token).await
}

pub fn same_problem(reply: Exchange, expected: &Exchange) {
    let reply = reply.problem(404);
    assert_eq!(reply.raw, expected.raw);
    assert_eq!(reply.response["headers"], expected.response["headers"]);
}
