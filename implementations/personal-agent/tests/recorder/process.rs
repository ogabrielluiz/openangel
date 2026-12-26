use std::{
    collections::BTreeMap,
    fs,
    io::{BufRead, BufReader, Read},
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Child, Command, ExitStatus, Stdio},
    time::Duration,
};

use reqwest::Method;
use serde_json::Value;

use crate::support::*;

pub(super) struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub(super) async fn launch(directory: &Path) -> (Process, Http, String) {
    let LoggedAgent {
        process,
        http,
        owner,
        ..
    } = launch_with(directory, &[], false).await;
    (process, http, owner)
}

pub(super) struct LoggedAgent {
    pub(super) process: Process,
    pub(super) http: Http,
    pub(super) owner: String,
    pub(super) lines: tokio::sync::mpsc::UnboundedReceiver<String>,
}

pub(super) async fn launch_logged(directory: &Path, flags: &[&str]) -> LoggedAgent {
    launch_with(directory, flags, true).await
}

async fn launch_with(directory: &Path, flags: &[&str], test_actions: bool) -> LoggedAgent {
    let mut command = command(directory, flags);
    if test_actions {
        command.env("OPENANGEL_TEST_ACTIONS", "1");
    }
    let mut child = Process(command.spawn().unwrap());
    let output = BufReader::new(child.0.stderr.take().unwrap()).lines();
    let (sender, mut lines) = tokio::sync::mpsc::unbounded_channel();
    std::thread::spawn(move || {
        for line in output.map_while(Result::ok) {
            let _ = sender.send(line);
        }
    });
    let (token_line, listening) = tokio::time::timeout(Duration::from_secs(2), async {
        let mut first = lines.recv().await.unwrap();
        if test_actions {
            assert!(
                first.contains("WARNING: OPENANGEL_TEST_ACTIONS=1"),
                "{first}"
            );
            first = lines.recv().await.unwrap();
        }
        if let Some(index) = flags.iter().position(|flag| *flag == "--clock-offset-file") {
            let file = Path::new(flags[index + 1]);
            assert_eq!(
                first,
                format!("The clock can be moved by the file {file:?} (demo and tests only).")
            );
            first = lines.recv().await.unwrap();
        }
        (first, lines.recv().await.unwrap())
    })
    .await
    .expect("the agent did not start");
    let token_path = token_line.strip_prefix("Owner token file: ").unwrap();
    let address = listening.strip_prefix("Listening on ").unwrap();
    let origin = format!("http://{address}");
    let owner = fs::read_to_string(token_path).unwrap().trim().to_string();
    let http = Http::new(origin, owner.clone());
    seed_private_notes(&http).await;
    LoggedAgent {
        process: child,
        http,
        owner,
        lines,
    }
}

/// Starts the agent, reads its two start-up lines, and then stops listening to its stderr,
/// as a terminal that went away does. Every later write to stderr fails in the agent.
pub(super) async fn launch_unheard(directory: &Path, flags: &[&str]) -> (Process, Http, String) {
    let mut child = spawn_with(directory, flags);
    let mut output = BufReader::new(child.0.stderr.take().unwrap());
    let mut line = || {
        let mut text = String::new();
        output.read_line(&mut text).unwrap();
        text.trim_end().to_owned()
    };
    let (token_line, listening) = (line(), line());
    drop(output);
    let token_path = token_line.strip_prefix("Owner token file: ").unwrap();
    let address = listening.strip_prefix("Listening on ").unwrap();
    let owner = fs::read_to_string(token_path).unwrap().trim().to_string();
    let http = Http::new(format!("http://{address}"), owner.clone());
    seed_private_notes(&http).await;
    let code = fs::read_to_string(directory.join("sign-in-code")).unwrap();
    (child, http, code.trim().to_owned())
}

fn spawn(directory: &Path) -> Process {
    spawn_with(directory, &[])
}

pub(super) fn spawn_with(directory: &Path, flags: &[&str]) -> Process {
    Process(command(directory, flags).spawn().unwrap())
}

fn command(directory: &Path, flags: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_openangel-agent"));
    command
        .args(["serve", "--listen", "127.0.0.1:0", "--data-dir"])
        .arg(directory)
        .args(flags)
        .env_remove("OPENANGEL_TEST_ACTIONS")
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    command
}

pub(super) async fn refusal(mut process: Process) -> (ExitStatus, String) {
    let status = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if let Some(status) = process.0.try_wait().unwrap() {
                break status;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the server must refuse startup and exit");
    let mut stderr = String::new();
    process
        .0
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    (status, stderr)
}

#[tokio::test]
async fn a_second_server_cannot_serve_the_same_data_directory() {
    let directory = scratch();
    let (first, _, _) = launch(directory.path()).await;
    let (status, stderr) = refusal(spawn(directory.path())).await;
    assert!(!status.success());
    assert!(
        stderr.contains(directory.path().to_str().unwrap()),
        "{stderr}"
    );
    drop(first);
    let (_restart, _, _) = launch(directory.path()).await;
}

type DirectorySnapshot = (u32, BTreeMap<String, (u32, Vec<u8>)>);

fn snapshot(directory: &Path) -> DirectorySnapshot {
    let mode = fs::metadata(directory).unwrap().permissions().mode();
    let files = fs::read_dir(directory)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            let file_mode = entry.metadata().unwrap().permissions().mode();
            (
                entry.file_name().into_string().unwrap(),
                (file_mode, fs::read(entry.path()).unwrap()),
            )
        })
        .collect();
    (mode, files)
}

#[tokio::test]
async fn the_directory_lock_takes_precedence_over_a_corrupt_database() {
    let directory = scratch();
    let path = directory.path();
    let lock_path = path.join("lock");
    fs::write(&lock_path, "existing lock file").unwrap();
    fs::set_permissions(&lock_path, fs::Permissions::from_mode(0o444)).unwrap();
    let lock = fs::File::open(lock_path).unwrap();
    lock.try_lock().unwrap();
    fs::write(path.join("openangel.sqlite"), "Not a database").unwrap();
    let before = snapshot(path);

    let (status, stderr) = refusal(spawn(path)).await;
    assert!(!status.success());
    assert!(stderr.contains("is in use"), "{stderr}");
    assert_eq!(snapshot(path), before);
    drop(lock);
}

async fn write_draft_three_directory(directory: &Path) {
    let agent = launch_logged(directory, &[]).await;
    let token = BENTO.token(&agent.http).await;
    let permission = BENTO
        .connect(
            &agent.http,
            &token,
            Terms::new(120, 120),
            Sharing::KeepCurrent,
        )
        .await;
    let pending = request(&agent.http, &token).await;
    assert!(
        agent
            .http
            .history()
            .await
            .iter()
            .any(|entry| { entry["permission"] == permission.id && entry["kind"] == "shared" })
    );
    let code_file = directory.join("sign-in-code");
    let code = fs::read_to_string(&code_file).unwrap();
    super::browser::signed_in_cookie(&agent.http, code.trim()).await;
    drop(agent);
    fs::remove_file(code_file).unwrap();

    // Draft 3 wrote the same session rows after sign-in with the owner token.
    let db = rusqlite::Connection::open(directory.join("openangel.sqlite")).unwrap();
    db.pragma_update(None, "user_version", 19).unwrap();
    let account = "ana\u{200b}@mail.example";
    assert_eq!(
        db.execute(
            "UPDATE requests SET account = ?1 WHERE id = ?2",
            [account, &pending],
        )
        .unwrap(),
        1
    );
    assert_eq!(
        db.execute(
            "UPDATE history SET event = json_set(event, '$.account', ?1)
             WHERE json_extract(event, '$.request') = ?2 AND json_extract(event, '$.kind') = 'requested'",
            [account, &pending],
        )
        .unwrap(),
        1
    );
}

#[tokio::test]
async fn an_incompatible_database_leaves_the_directory_untouched() {
    for version in [
        None,
        Some(0),
        Some(3),
        Some(5),
        Some(6),
        Some(19),
        Some(20),
        Some(999),
    ] {
        let directory = scratch();
        let path = directory.path().join("openangel.sqlite");
        if version == Some(19) {
            write_draft_three_directory(directory.path()).await;
        } else if let Some(version) = version {
            let db = rusqlite::Connection::open(&path).unwrap();
            db.pragma_update(None, "user_version", version).unwrap();
            db.execute_batch(
                "CREATE TABLE notes (text TEXT NOT NULL);
                 INSERT INTO notes VALUES ('keep this note');",
            )
            .unwrap();
        } else {
            fs::write(&path, "Not a database").unwrap();
        }
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        if version == Some(3) {
            let lock = directory.path().join("lock");
            fs::write(&lock, "existing lock file").unwrap();
            fs::set_permissions(lock, fs::Permissions::from_mode(0o644)).unwrap();
        }
        let original = snapshot(directory.path());

        let (status, error) = refusal(spawn(directory.path())).await;
        assert!(!status.success(), "schema {version:?}");
        if version == Some(999) {
            assert!(
                error.contains("newer version") && error.contains("Use that version"),
                "{error}"
            );
        } else {
            assert!(
                error.contains("Unsupported OpenAngel database format")
                    && error.contains("stop each permission there first")
                    && error.contains("use a new data directory"),
                "schema {version:?}: {error}"
            );
        }
        assert_eq!(snapshot(directory.path()), original, "schema {version:?}");
    }
}

#[tokio::test]
async fn a_current_version_with_an_altered_schema_is_refused() {
    for change in [
        "DROP TABLE notes",
        "CREATE TABLE extra (value TEXT)",
        "ALTER TABLE notes ADD COLUMN extra TEXT",
    ] {
        let directory = scratch();
        let (agent, _, _) = launch(directory.path()).await;
        drop(agent);
        let db = rusqlite::Connection::open(directory.path().join("openangel.sqlite")).unwrap();
        db.execute_batch(change).unwrap();
        drop(db);
        let before = snapshot(directory.path());

        let (status, stderr) = refusal(spawn(directory.path())).await;
        assert!(!status.success(), "{change}");
        assert!(
            stderr.contains("Unsupported OpenAngel database format"),
            "{change}: {stderr}"
        );
        assert_eq!(snapshot(directory.path()), before, "{change}");
    }
}

#[tokio::test]
async fn a_journal_from_a_start_that_died_before_its_commit_is_rolled_back() {
    let directory = scratch();
    let (agent, _, _) = launch(directory.path()).await;
    drop(agent);
    let database = directory.path().join("openangel.sqlite");
    let mut journal = vec![0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7];
    for field in [0u32, 0x1234, 0, 512, 4096] {
        journal.extend(field.to_be_bytes());
    }
    journal.resize(512, 0);
    fs::write(directory.path().join("openangel.sqlite-journal"), journal).unwrap();

    let (_agent, _, _) = launch(directory.path()).await;
    let tables: i64 = rusqlite::Connection::open(database)
        .unwrap()
        .query_row(
            "SELECT COUNT(*) FROM sqlite_schema WHERE name = 'permissions'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(tables, 1);
}

/// Leaves a database as a kill during a commit does: every page is written but the last one.
fn cut_off_a_commit(path: &Path, change: &str) {
    let mut db = rusqlite::Connection::open(path).unwrap();
    // The journal is then complete before the commit.
    db.execute_batch("PRAGMA synchronous = OFF").unwrap();
    let tx = db.transaction().unwrap();
    tx.execute_batch(change).unwrap();
    let journal = path.with_extension("sqlite-journal");
    let undo = fs::read(&journal).unwrap();
    tx.commit().unwrap();
    drop(db);
    let written = fs::read(path).unwrap();
    fs::write(path, &written[..written.len() - 4096]).unwrap();
    fs::write(journal, undo).unwrap();
}

#[tokio::test]
async fn a_kill_during_a_commit_does_not_stop_the_next_start() {
    for first_start in [true, false] {
        let directory = scratch();
        if !first_start {
            drop(launch(directory.path()).await);
        }
        let change = if first_start {
            "CREATE TABLE notes (text TEXT NOT NULL)"
        } else {
            "INSERT INTO notes (id, text, created_at) VALUES ('cut-off', printf('%.9000c', 'x'), 0)"
        };
        cut_off_a_commit(&directory.path().join("openangel.sqlite"), change);

        let (_agent, http, _) = launch(directory.path()).await;
        let notes = http.owner(Method::GET, "/owner/notes", Value::Null);
        let notes = notes.await.expect(200).body.to_string();
        assert!(!notes.contains("cut-off"), "{notes}");
    }
}

#[tokio::test]
async fn a_current_database_still_opens_after_sqlite_adds_its_own_tables() {
    let directory = scratch();
    let (agent, _, _) = launch(directory.path()).await;
    drop(agent);
    let db = rusqlite::Connection::open(directory.path().join("openangel.sqlite")).unwrap();
    db.execute_batch("ANALYZE").unwrap();
    let statistics: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM sqlite_schema WHERE name = 'sqlite_stat1'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(statistics, 1);
    drop(db);

    let (_agent, _, _) = launch(directory.path()).await;
}

#[tokio::test]
async fn the_agents_origin_is_https_or_loopback_http() {
    for origin in ["http://agent.example", "http://localhost:8787"] {
        let directory = scratch();
        let child = Command::new(env!("CARGO_BIN_EXE_openangel-agent"))
            .args(["serve", "--listen", "127.0.0.1:0", "--origin", origin])
            .arg("--data-dir")
            .arg(directory.path())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let (status, stderr) = refusal(Process(child)).await;
        assert!(!status.success(), "{origin}");
        assert!(stderr.contains("origin"), "{origin}: {stderr}");
        assert!(fs::read_dir(directory.path()).unwrap().next().is_none());
    }
}

#[tokio::test]
async fn a_newer_version_in_the_write_ahead_log_is_refused_without_changes() {
    let directory = scratch();
    let (server, _, _) = launch(directory.path()).await;
    drop(server);
    let path = directory.path().join("openangel.sqlite");
    let db = rusqlite::Connection::open(&path).unwrap();
    db.set_db_config(
        rusqlite::config::DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE,
        true,
    )
    .unwrap();
    db.execute_batch(
        "PRAGMA journal_mode = WAL; PRAGMA wal_autocheckpoint = 0; PRAGMA user_version = 999;",
    )
    .unwrap();
    drop(db);
    fs::remove_file(directory.path().join("openangel.sqlite-shm")).unwrap();
    fs::remove_file(directory.path().join("lock")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o644)).unwrap();
    let original = snapshot(directory.path());
    assert!(original.1.contains_key("openangel.sqlite-wal"));

    let (status, error) = refusal(spawn(directory.path())).await;
    assert!(!status.success());
    assert!(
        error.contains("newer version") && error.contains("Use that version"),
        "{error}"
    );
    assert_eq!(snapshot(directory.path()), original);
}

#[tokio::test]
async fn a_token_keeps_working_after_restart() {
    let directory = scratch();
    let LoggedAgent {
        process: first,
        http,
        ..
    } = launch_logged(directory.path(), &[]).await;
    let secret = BENTO.register(&http).await;
    let initial = field(
        &http.token(BENTO.id, &secret).await.expect(200).body,
        "access_token",
    );
    let Connected { id, token, .. } = BENTO
        .connect(&http, &initial, Terms::new(120, 120), Sharing::KeepCurrent)
        .await;
    drop(first);
    let (_second, http, _) = launch(directory.path()).await;
    let response = http.read_received(&id, &token, 1).await.expect(200);
    assert_eq!(response.body["answer"]["text"], BENTO.answer);

    let bytes = fs::read(directory.path().join("openangel.sqlite")).unwrap();
    for credential in [&token, &secret] {
        assert!(
            !bytes
                .windows(credential.len())
                .any(|part| part == credential.as_bytes())
        );
    }
}

#[tokio::test]
async fn neither_agent_address_accepts_empty_userinfo() {
    let url = "http://@127.0.0.1/";
    for (flag, flags) in [
        ("--origin", vec!["--origin", url]),
        (
            "--draft-endpoint",
            vec!["--draft-endpoint", url, "--draft-model", "fixture-model"],
        ),
    ] {
        let directory = scratch();
        let (status, stderr) = refusal(spawn_with(directory.path(), &flags)).await;
        assert!(!status.success(), "{flag}");
        assert!(
            stderr.contains(flag.trim_start_matches("--").replace('-', " ").as_str())
                || stderr.contains(flag),
            "{stderr}"
        );
        assert!(fs::read_dir(directory.path()).unwrap().next().is_none());
    }
}

#[tokio::test]
async fn scripted_decisions_require_startup_opt_in() {
    for enabled in [false, true] {
        let directory = scratch();
        let agent = launch_with(directory.path(), &[], enabled).await;
        let token = BENTO.token(&agent.http).await;
        let asked = agent
            .http
            .ask(Some(&token), BENTO.ask_body(Terms::new(60, 10)))
            .await
            .expect(201);
        let request = field(&asked.body, "request");
        let path = format!("/owner/requests/{request}");
        agent
            .http
            .send(Method::POST, &path, None, BENTO.share(Sharing::KeepCurrent))
            .await
            .problem(401);
        agent
            .http
            .owner(Method::GET, &path, Value::Null)
            .await
            .expect(200);
        agent
            .http
            .decide(&request, BENTO.share(Sharing::KeepCurrent))
            .await
            .expect(if enabled { 200 } else { 404 });
        let permissions = agent
            .http
            .owner(Method::GET, "/owner/permissions", Value::Null)
            .await
            .expect(200);
        assert_eq!(
            permissions.body["permissions"].as_array().unwrap().len(),
            usize::from(enabled)
        );
        if !enabled {
            agent
                .http
                .owner(Method::GET, &path, Value::Null)
                .await
                .expect(200);
        }
    }
}

async fn unknown_owner_post(agent: &LoggedAgent, path: &str) {
    super::limits::expect_before_body(&agent.http, path, Some(&agent.owner), 404).await;
    agent
        .http
        .owner(Method::POST, path, Value::Null)
        .await
        .problem(404);
}

#[tokio::test]
async fn only_the_scripted_decision_post_changes_with_test_actions() {
    for enabled in [true, false] {
        let directory = scratch();
        let agent = launch_with(directory.path(), &[], enabled).await;
        let token = BENTO.token(&agent.http).await;
        let request = request(&agent.http, &token).await;
        let path = format!("/owner/requests/{request}");
        let oversized = Value::String("x".repeat(64 * 1024 + 1));

        agent
            .http
            .owner(Method::GET, &path, Value::Null)
            .await
            .expect(200);
        if enabled {
            agent
                .http
                .owner(Method::POST, &path, oversized.clone())
                .await
                .problem(413);
        } else {
            unknown_owner_post(&agent, &path).await;
        }
        unknown_owner_post(&agent, &format!("{path}/extra")).await;
        agent
            .http
            .owner(Method::POST, "/owner/notes", oversized)
            .await
            .problem(413);
    }
}

#[tokio::test]
async fn scripted_decisions_require_a_loopback_origin() {
    let directory = scratch();
    let child = command(directory.path(), &["--origin", "https://agent.example"])
        .env("OPENANGEL_TEST_ACTIONS", "1")
        .spawn()
        .unwrap();
    let (status, error) = refusal(Process(child)).await;
    assert!(!status.success());
    assert!(
        error.contains("OPENANGEL_TEST_ACTIONS requires a loopback origin"),
        "{error}"
    );
    assert!(fs::read_dir(directory.path()).unwrap().next().is_none());
}
