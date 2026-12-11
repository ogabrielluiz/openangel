use std::{fs, os::unix::fs::PermissionsExt};

use chrono::TimeDelta;
use serde_json::Value;

use super::*;

#[tokio::test]
async fn the_owner_signs_in_and_returns_to_the_requested_path() {
    let server = Server::start_browser(Script::new(&[FIRST, SECOND])).await;
    let token = BENTO.token(&server.http).await;
    let id = request(&server.http, &token).await;
    let path = format!("{CONNECT}{id}");
    let response = server.http.page(Method::GET, &path).send().await.unwrap();
    assert_eq!(response.status(), 303);
    let location = response.headers()[header::LOCATION]
        .to_str()
        .unwrap()
        .to_owned();
    assert!(location.starts_with("/sign-in?"));
    assert!(!response.text().await.unwrap().contains(BENTO.question));
    let login = page(
        server
            .http
            .page(Method::GET, &location)
            .send()
            .await
            .unwrap(),
        200,
    )
    .await;
    assert!(login.contains(&format!("name=\"next\" value=\"{path}\"")));
    let wrong = sign_in(&server, "wrong", &path).await;
    assert!(!wrong.headers().contains_key(header::SET_COOKIE));
    assert!(page(wrong, 200).await.contains("That code is not right."));
    let right = sign_in(&server, &code(&server), &path).await;
    assert_eq!(right.status(), 303);
    assert_eq!(right.headers()[header::LOCATION], path);
    let cookie = right.headers()[header::SET_COOKIE].to_str().unwrap();
    assert!(cookie.contains("; HttpOnly; SameSite=Lax; Path=/; Max-Age=43200"));
    assert!(!cookie.contains("Secure"));
    let cookie = cookie.split(';').next().unwrap();
    let opened = server
        .http
        .page(Method::GET, &path)
        .header(header::COOKIE, cookie)
        .send()
        .await
        .unwrap();
    assert!(page(opened, 200).await.contains(BENTO.question));
}

#[tokio::test]
async fn only_sharing_paths_are_followed_after_sign_in() {
    let server = Server::start_browser(Script::new(&[])).await;
    let code = code(&server);
    for next in [
        "//other.example",
        "/\tother.example",
        "/permissions/p_x/stop",
        "https://other.example/openangel/connect/r_x",
        "/openangel/connect/r_x?mode=current",
        "/openangel/connect/",
        "/openangel/connect/r_x/",
    ] {
        let response = sign_in(&server, &code, next).await;
        assert_eq!(response.headers()[header::LOCATION], "/");
    }
    let response = sign_in(&server, &code, "/openangel/connect/r_x").await;
    assert_eq!(
        response.headers()[header::LOCATION],
        "/openangel/connect/r_x"
    );
}

#[tokio::test]
async fn the_host_gate_is_only_for_browser_routes() {
    let server = Server::start_browser(Script::new(&[])).await;
    let http = &server.http;
    let token = BENTO.token(http).await;
    let request = http
        .page(Method::GET, "/sign-in")
        .header(header::HOST, "other.example")
        .send()
        .await
        .unwrap();
    assert_eq!(request.status(), 403);
    let response = http
        .page(Method::POST, "/openangel/permissions")
        .header(header::HOST, "other.example")
        .bearer_auth(token)
        .json(&BENTO.ask_body(Terms::new(60, 10)))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 201);
}

#[tokio::test]
async fn sign_out_checks_the_form_and_expires_the_session() {
    let visit = Visit::start(Script::new(&[])).await;
    let home = page(visit.get("/").await, 200).await;
    assert_eq!(visit.post("/sign-out", "csrf=wrong").await.status(), 403);
    let response = visit
        .post("/sign-out", &format!("csrf={}", csrf(&home)))
        .await;
    assert_eq!(response.status(), 303);
    assert!(
        response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .contains("Max-Age=0")
    );
    assert_eq!(visit.get("/").await.status(), 303);

    let visit = Visit::start(Script::new(&[])).await;
    visit.server.clock.advance(TimeDelta::hours(12));
    assert_eq!(visit.get("/").await.status(), 303);
}

#[tokio::test]
async fn owner_token_and_browser_code_open_different_doors() {
    let server = Server::start_browser(Script::new(&[])).await;
    let owner =
        std::fs::read_to_string(openangel_agent::Agent::owner_token_path(server.data.path()))
            .unwrap();
    let wrong = sign_in(&server, owner.trim(), "/").await;
    assert!(!wrong.headers().contains_key(header::SET_COOKIE));
    assert!(page(wrong, 200).await.contains("That code is not right."));
    let code = code(&server);
    assert_eq!(sign_in(&server, &code, "/").await.status(), 303);
    let rejected = server
        .http
        .page(Method::GET, "/owner/permissions")
        .bearer_auth(code)
        .send()
        .await
        .unwrap();
    assert_eq!(rejected.status(), 401);
    server
        .http
        .owner(Method::GET, "/owner/permissions", serde_json::Value::Null)
        .await
        .expect(200);
}

#[tokio::test]
async fn introducing_the_sign_in_code_retires_existing_sessions_once() {
    use crate::process::{launch, launch_logged};

    let directory = scratch();
    let path = directory.path();
    let owner_file = path.join("owner-token");
    let code_file = path.join("sign-in-code");
    let first = launch_logged(path, &[]).await;
    let owner = first.owner.clone();
    let token = BENTO.token(&first.http).await;
    let permission = BENTO
        .connect(
            &first.http,
            &token,
            Terms::new(120, 120),
            Sharing::KeepCurrent,
        )
        .await;
    let legacy_cookie =
        signed_in_cookie(&first.http, fs::read_to_string(&code_file).unwrap().trim()).await;
    assert_eq!(
        home_with_cookie(&first.http, &legacy_cookie).await.status(),
        200
    );
    let history = first.http.history().await;
    drop(first);

    // A pre-split directory has the same session rows and only the owner credential.
    fs::remove_file(&code_file).unwrap();
    mark_as_pre_upgrade(path);
    fs::set_permissions(&owner_file, fs::Permissions::from_mode(0o644)).unwrap();
    let (upgraded, http, upgraded_owner) = launch(path).await;
    let refused = home_with_cookie(&http, &legacy_cookie).await;
    assert_eq!(refused.status(), 303);
    assert!(
        refused.headers()[header::LOCATION]
            .to_str()
            .unwrap()
            .starts_with("/sign-in?")
    );
    assert_eq!(upgraded_owner, owner);
    let permissions = http
        .send(
            Method::GET,
            "/owner/permissions",
            Some(&format!("Bearer {owner}")),
            Value::Null,
        )
        .await
        .expect(200);
    assert_eq!(permissions.body["permissions"][0]["id"], permission.id);
    assert_eq!(http.history().await, history);
    for file in [&owner_file, &code_file] {
        assert_eq!(
            fs::metadata(file).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    let code = fs::read_to_string(&code_file).unwrap();
    let new_cookie = signed_in_cookie(&http, code.trim()).await;
    drop(upgraded);
    let (_restarted, http, _) = launch(path).await;
    assert_eq!(fs::read_to_string(&code_file).unwrap(), code);
    assert_eq!(home_with_cookie(&http, &new_cookie).await.status(), 200);
}

#[tokio::test]
async fn a_staged_upgrade_retires_sessions_even_with_a_sign_in_code_file() {
    use crate::process::launch;

    let directory = scratch();
    let path = directory.path();
    let (first, http, owner) = launch(path).await;
    let code_file = path.join("sign-in-code");
    let code = fs::read_to_string(&code_file).unwrap();
    // The owner-token-era issuer stored the same hash, expiry and CSRF fields.
    let legacy_cookie = signed_in_cookie(&http, code.trim()).await;
    assert_eq!(home_with_cookie(&http, &legacy_cookie).await.status(), 200);
    drop(first);
    mark_as_pre_upgrade(path);

    let (_upgraded, http, upgraded_owner) = launch(path).await;
    let response = home_with_cookie(&http, &legacy_cookie).await;
    assert_eq!(response.status(), 303);
    assert!(
        response.headers()[header::LOCATION]
            .to_str()
            .unwrap()
            .starts_with("/sign-in?")
    );
    assert_eq!(fs::read_to_string(&code_file).unwrap(), code);
    assert_eq!(upgraded_owner, owner);
    http.send(
        Method::GET,
        "/owner/permissions",
        Some(&format!("Bearer {owner}")),
        Value::Null,
    )
    .await
    .expect(200);
}

#[tokio::test]
async fn a_marked_database_keeps_new_sessions_and_stays_unchanged_on_restart() {
    use crate::process::launch;

    let directory = scratch();
    let path = directory.path();
    let database = path.join("openangel.sqlite");
    let (fixture, http, _) = launch(path).await;
    let token = BENTO.token(&http).await;
    request(&http, &token).await;
    drop(fixture);
    mark_as_pre_upgrade(path);

    let (first, http, _) = launch(path).await;
    let code = fs::read_to_string(path.join("sign-in-code")).unwrap();
    let cookie = signed_in_cookie(&http, code.trim()).await;
    assert_eq!(home_with_cookie(&http, &cookie).await.status(), 200);
    drop(first);
    let before = fs::read(&database).unwrap();

    let (second, http, _) = launch(path).await;
    assert_eq!(home_with_cookie(&http, &cookie).await.status(), 200);
    drop(second);
    assert!(
        fs::read(&database).unwrap() == before,
        "startup changed the database"
    );
    let application_id: i64 = rusqlite::Connection::open(database)
        .unwrap()
        .pragma_query_value(None, "application_id", |row| row.get(0))
        .unwrap();
    assert_ne!(
        application_id, 0,
        "startup did not persist the upgrade marker"
    );
}

async fn home_with_cookie(http: &Http, cookie: &str) -> Response {
    http.page(Method::GET, "/")
        .header(header::COOKIE, cookie)
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn home_warns_only_when_scripted_decisions_are_enabled() {
    let ordinary = Visit::start(Script::new(&[])).await;
    let scripted = Visit::sign_in(Server::start().await).await;
    let warning = "Test actions are on. Scripts can make sharing decisions.";
    assert!(!page(ordinary.get("/").await, 200).await.contains(warning));
    assert!(page(scripted.get("/").await, 200).await.contains(warning));
}

#[tokio::test]
async fn sign_in_rejects_posts_from_other_sites() {
    let server = Server::start_browser(Script::new(&[])).await;
    let code = code(&server);
    for site in ["cross-site", "same-site", "none", "same-origin"] {
        let response = server
            .http
            .page(Method::POST, "/sign-in")
            .header("sec-fetch-site", site)
            .header(header::ORIGIN, "null")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(serde_urlencoded::to_string([("code", &code)]).unwrap())
            .send()
            .await
            .unwrap();
        let expected = if site == "same-origin" { 303 } else { 403 };
        assert_eq!(response.status(), expected, "{site}");
        assert_eq!(
            response.headers().contains_key(header::SET_COOKIE),
            expected == 303
        );
    }
}

#[tokio::test]
async fn mixed_fetch_site_headers_are_refused_on_sign_in_and_decision() {
    let visit = Visit::start(Script::new(&[FIRST])).await;
    let http = visit.http();
    let token = BENTO.token(http).await;
    let id = request(http, &token).await;
    let path = format!("{CONNECT}{id}");
    let shown = page(visit.get(&path).await, 200).await;
    let sign_in = http
        .page(Method::POST, "/sign-in")
        .header("sec-fetch-site", "same-origin")
        .header("sec-fetch-site", "cross-site")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(serde_urlencoded::to_string([("code", code(&visit.server))]).unwrap())
        .send()
        .await
        .unwrap();
    let decision = http
        .page(Method::POST, &path)
        .header("sec-fetch-site", "same-origin")
        .header("sec-fetch-site", "cross-site")
        .header(header::COOKIE, &visit.cookie)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(format!(
            "{}&decision=share&mode=once&keep=0",
            checked_preview(&shown)
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(
        (sign_in.status().as_u16(), decision.status().as_u16()),
        (403, 403)
    );
    assert!(!sign_in.headers().contains_key(header::SET_COOKIE));
    http.owner(Method::GET, &format!("/owner/requests/{id}"), Value::Null)
        .await
        .expect(200);
}
