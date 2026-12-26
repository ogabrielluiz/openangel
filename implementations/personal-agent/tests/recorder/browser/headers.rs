use super::*;

fn headers(response: &Response) {
    let fields = response.headers();
    assert_eq!(fields[header::CONTENT_TYPE], "text/html; charset=utf-8");
    assert_eq!(
        fields[header::CONTENT_SECURITY_POLICY],
        "default-src 'none'; style-src 'self'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'"
    );
    assert_eq!(fields[header::REFERRER_POLICY], "no-referrer");
    assert_eq!(fields[header::X_FRAME_OPTIONS], "DENY");
    assert_eq!(fields[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert_eq!(fields["cross-origin-opener-policy"], "same-origin");
    assert_eq!(fields["cross-origin-resource-policy"], "same-origin");
    assert_eq!(fields[header::CACHE_CONTROL], "no-store");
}

#[tokio::test]
async fn consent_path_redirects_and_errors_suppress_referrers() {
    let server = Server::start_browser(Script::new(&[])).await;
    let token = BENTO.token(&server.http).await;
    let id = request(&server.http, &token).await;
    let path = format!("{CONNECT}{id}");
    let get = || server.http.page(Method::GET, &path);
    let redirect = get().send().await.unwrap();
    assert_eq!(redirect.status(), 303);
    assert!(
        redirect.headers()[header::LOCATION]
            .to_str()
            .unwrap()
            .starts_with("/sign-in?")
    );
    let error = server.http.page(Method::PUT, &path).send().await.unwrap();
    assert_eq!(error.status(), 405);
    let refused = get()
        .header(header::HOST, "other.example")
        .send()
        .await
        .unwrap();
    assert_eq!(refused.status(), 403);
    for response in [redirect, error, refused] {
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        assert_eq!(response.headers()[header::REFERRER_POLICY], "no-referrer");
    }
}

#[tokio::test]
async fn the_stylesheet_is_public_but_obeys_the_host_gate() {
    let server = Server::start_browser(Script::new(&[])).await;
    let request = || server.http.page(Method::GET, "/screen.css");
    let response = request().send().await.unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "text/css");
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    assert_eq!(
        response.headers()["cross-origin-resource-policy"],
        "same-origin"
    );
    let style = response.text().await.unwrap();
    assert!(style.contains(".share:has(#keep-11"));
    assert!(style.contains(".share .panel--sends{display:block}"));
    assert_eq!(
        request()
            .header(header::HOST, "other.example")
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
}

#[tokio::test]
async fn every_browser_page_has_the_same_headers_and_no_script() {
    let visit = Visit::start(Script::new(&[FIRST, SECOND])).await;
    let token = BENTO.token(visit.http()).await;
    let id = request(visit.http(), &token).await;
    let path = format!("{CONNECT}{id}");
    let share = visit.get(&path).await;
    headers(&share);
    assert!(!share.headers().contains_key(header::REFRESH));
    let markup = page(share, 200).await;
    assert!(!markup.contains("<script"));
    assert!(markup.contains(r#"<div class="panel panel--sends" hidden>"#));
    assert!(markup.contains(r#"name="decision" value="share" hidden>"#));
    let post = format!(
        "{}&mode=current&decision=share&keep=0",
        checked_preview(&markup)
    );
    let back = visit.post(&path, &post).await;
    headers(&back);
    let (_, permission) = super::choice::destination(back, &id).await;
    for (response, status) in [
        (visit.get("/sign-in").await, 200),
        (sign_in(&visit.server, "wrong", "/").await, 200),
        (
            visit
                .get(&format!("/permissions/{}", permission.unwrap()))
                .await,
            200,
        ),
        (visit.get("/").await, 200),
        (visit.get(&path).await, 200),
        (visit.get(&format!("{CONNECT}unknown")).await, 404),
        (visit.get("/permissions/unknown").await, 404),
        (visit.post(&path, "csrf=wrong").await, 403),
    ] {
        headers(&response);
        assert!(!response.headers().contains_key(header::REFRESH));
        assert!(!page(response, status).await.contains("<script"));
    }
}
