use chrono::TimeDelta;
use reqwest::Method;
use serde_json::{Value, json};

use crate::{recording::Recording, support::*};

async fn company_token(steps: &mut Recording, http: &Http, company: &Fixture) -> String {
    let secret = company.register(http).await;
    let exchange = http.token(company.id, &secret).await.expect(200);
    field(
        &steps.wire(
            &format!("{}-token", company.id),
            &format!("{} obtains a token", company.name),
            company.id,
            "The client credentials identify the company.",
            exchange,
        ),
        "access_token",
    )
}

pub(crate) async fn run() {
    let server = Server::start().await;
    let http = &server.http;
    let mut steps = Recording::default();
    steps.note("The person registers Bento and Tiffin with fixed return addresses. The recorded agent ran on a loopback port. Each return below names it as `https://personal-agent.example`.");
    let named = |back: url::Url| {
        let public = in_query("https://personal-agent.example");
        back.as_str().replace(&in_query(&http.base), &public)
    };
    let bento = company_token(&mut steps, http, &BENTO).await;
    let tiffin = company_token(&mut steps, http, &TIFFIN).await;

    let lunch = field(
        &steps.wire(
            "bento-asks",
            "Bento asks for a lunch permission",
            BENTO.id,
            "The company receives a request handle and a deadline.",
            http.ask(Some(&bento), BENTO.ask_body(Terms::new(2592000, 86400)))
                .await
                .expect(201),
        ),
        "request",
    );
    let dinner = field(&steps.wire(
        "tiffin-asks", "Tiffin asks for a dinner permission", TIFFIN.id,
        "The proposed dinner terms allow a 60-second share and a 15-second use deadline after each read.",
        http.ask(Some(&tiffin), TIFFIN.ask_body(Terms::new(60, 15))).await.expect(201),
    ), "request");

    let lunch_return = destination(http.decide(&lunch, BENTO.share(Sharing::KeepCurrent)).await);
    let lunch_id = permission_from(&lunch_return);
    steps.note(&format!("The person approves the lunch text and chooses to keep it current. The browser goes to `{}`.", named(lunch_return)));
    let dinner_return = destination(http.decide(&dinner, TIFFIN.share(Sharing::ShareOnce)).await);
    let dinner_id = permission_from(&dinner_return);
    steps.note(&format!(
        "The person approves the dinner text and chooses to share once. The browser goes to `{}`.",
        named(dinner_return)
    ));

    server.clock.advance(TimeDelta::seconds(5));
    steps.wire(
        "bento-wrong-request",
        "Bento reads with the wrong request",
        BENTO.id,
        "The permission is unavailable with this handle.",
        http.read(&format!("{lunch_id}?request={dinner}"), Some(&bento))
            .await
            .problem(404),
    );
    steps.wire(
        "bento-no-query",
        "Bento reads without a query",
        BENTO.id,
        "The reply is identical to the read with the wrong request.",
        http.read(&lunch_id, Some(&bento)).await.problem(404),
    );
    steps.wire(
        "bento-first-read",
        "Bento reads version 1",
        BENTO.id,
        "Bento sends the request handle it kept in the browser session.",
        http.read(&format!("{lunch_id}?request={lunch}"), Some(&bento))
            .await
            .expect(200),
    );
    steps.wire(
        "tiffin-first-read",
        "Tiffin reads its share-once answer",
        TIFFIN.id,
        "The answer's use deadline comes before the permission expires.",
        http.read(&format!("{dinner_id}?request={dinner}"), Some(&tiffin))
            .await
            .expect(200),
    );
    steps.wire(
        "tiffin-reads-bento-id",
        "Tiffin tries Bento's permission",
        TIFFIN.id,
        "The token belongs to a different company.",
        http.read(&format!("{lunch_id}?request={lunch}"), Some(&tiffin))
            .await
            .problem(404),
    );

    server.clock.advance(TimeDelta::seconds(5));
    steps.wire(
        "bento-acknowledges",
        "Bento reads again with received",
        BENTO.id,
        "Bento reports that it kept version 1. The read moves the use deadline forward.",
        http.read(&format!("{lunch_id}?received=1"), Some(&bento))
            .await
            .expect(200),
    );
    let answers = format!("/owner/answers/{lunch_id}");
    http.owner(
        Method::POST,
        &answers,
        json!({"text": "I like Thai curries and lentil soup for lunch."}),
    )
    .await
    .expect(200);
    steps.note("The person approves new wording for Bento.");
    steps.wire(
        "bento-reads-version-2",
        "Bento reads version 2",
        BENTO.id,
        "The revised text takes effect immediately.",
        http.read(&format!("{lunch_id}?received=1"), Some(&bento))
            .await
            .expect(200),
    );

    http.owner(Method::DELETE, &answers, Value::Null)
        .await
        .expect(204);
    steps.note("The person sets the lunch answer aside. The permission stays active.");
    steps.wire(
        "bento-reads-empty",
        "Bento reads an empty answer",
        BENTO.id,
        "Bento deletes the text it held.",
        http.read(&format!("{lunch_id}?received=2"), Some(&bento))
            .await
            .expect(200),
    );

    server.clock.advance(TimeDelta::seconds(50));
    steps.wire(
        "tiffin-reads-expired",
        "Tiffin reads at its deadline",
        TIFFIN.id,
        "The permission has expired and the token still works.",
        http.read(&format!("{dinner_id}?received=1"), Some(&tiffin))
            .await
            .expect(200),
    );
    http.owner(
        Method::DELETE,
        &format!("/owner/permissions/{lunch_id}"),
        Value::Null,
    )
    .await
    .expect(204);
    steps.note("The person revokes Bento's permission.");
    steps.wire(
        "bento-reads-revoked",
        "Bento reads the revoked permission",
        BENTO.id,
        "Bento stops reading the permission and retains no text.",
        http.read(&format!("{lunch_id}?received=2"), Some(&bento))
            .await
            .expect(200),
    );

    let declined = field(
        &steps.wire(
            "bento-asks-again",
            "Bento starts another request",
            BENTO.id,
            "A new request has its own handle and deadline.",
            http.ask(Some(&bento), BENTO.ask_body(Terms::new(2592000, 86400)))
                .await
                .expect(201),
        ),
        "request",
    );
    let back = destination(
        http.decide(&declined, json!({"decision": "doNotShare"}))
            .await,
    );
    steps.note(&format!(
        "The person chooses not to share. The browser goes to `{}`.",
        named(back)
    ));
    steps.verify();
}
