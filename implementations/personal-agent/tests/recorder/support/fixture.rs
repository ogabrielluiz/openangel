use super::*;

pub struct Fixture {
    pub id: &'static str,
    pub name: &'static str,
    pub question: &'static str,
    pub purpose: &'static str,
    pub answer: &'static str,
}

pub const BENTO: Fixture = Fixture {
    id: "bento",
    name: "Bento",
    question: "What should we know about your weekday lunch tastes to recommend meals?",
    purpose: "Recommend weekday lunches in the Bento app",
    answer: "I like Thai curries and noodle soups for lunch.",
};

pub const TIFFIN: Fixture = Fixture {
    id: "tiffin",
    name: "Tiffin",
    question: "What should we know about your dinner tastes to plan your weekly menu?",
    purpose: "Plan the weekly dinner menu in Tiffin",
    answer: "I prefer vegetable stews and grilled fish for dinner.",
};

#[derive(Clone, Copy, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Sharing {
    ShareOnce,
    KeepCurrent,
    KeepCurrentUnseen,
}

#[derive(Clone, Copy)]
pub struct Terms {
    lasts: i64,
    stop_within: i64,
}

impl Terms {
    pub fn new(lasts: i64, stop_within: i64) -> Self {
        Self { lasts, stop_within }
    }
}

pub struct Connected {
    pub id: String,
    pub token: String,
    pub request: String,
}

impl Fixture {
    pub fn registration(&self) -> Value {
        json!({
            "clientId": self.id, "name": self.name,
            "returnAddress": self.return_address(),
        })
    }

    pub fn return_address(&self) -> String {
        format!("https://{}.example/agent/return", self.id)
    }

    /// Where the browser goes when the person does not share.
    pub fn declined(&self, http: &Http, request: &str) -> String {
        let agent = in_query(&http.base);
        format!("{}?iss={agent}&request={request}", self.return_address())
    }

    pub fn ask_body(&self, terms: Terms) -> Value {
        json!({
            "question": self.question, "purpose": self.purpose,
            "account": "ana@mail.example", "lastsSeconds": terms.lasts,
            "stopWithinSeconds": terms.stop_within,
        })
    }

    /// Asks this question with the token of any company.
    pub async fn request(&self, http: &Http, token: &str) -> String {
        let body = self.ask_body(Terms::new(60, 10));
        field(
            &http.ask(Some(token), body).await.expect(201).body,
            "request",
        )
    }

    pub fn share(&self, mode: Sharing) -> Value {
        json!({"decision": "share", "text": self.answer, "mode": mode})
    }

    pub async fn token(&self, http: &Http) -> String {
        let secret = self.register(http).await;
        field(
            &http.token(self.id, &secret).await.expect(200).body,
            "access_token",
        )
    }

    pub async fn connect(
        &self,
        http: &Http,
        token: &str,
        terms: Terms,
        mode: Sharing,
    ) -> Connected {
        let request = field(
            &http
                .ask(Some(token), self.ask_body(terms))
                .await
                .expect(201)
                .body,
            "request",
        );
        let id = permission_from(&destination(http.decide(&request, self.share(mode)).await));
        http.read_with_request(&id, token, &request)
            .await
            .expect(200);
        Connected {
            id,
            token: token.to_owned(),
            request,
        }
    }

    pub async fn register(&self, http: &Http) -> String {
        field(
            &http
                .owner(Method::POST, "/owner/clients", self.registration())
                .await
                .expect(201)
                .body,
            "clientSecret",
        )
    }
}

impl Http {
    pub async fn read_with_request(&self, id: &str, token: &str, request: &str) -> Exchange {
        let query = serde_urlencoded::to_string([("request", request)]).unwrap();
        self.read(&format!("{id}?{query}"), Some(token)).await
    }

    pub async fn read_received(&self, id: &str, token: &str, version: u32) -> Exchange {
        self.read(&format!("{id}?received={version}"), Some(token))
            .await
    }

    pub async fn history(&self) -> Vec<Value> {
        self.owner(Method::GET, "/owner/history", Value::Null)
            .await
            .expect(200)
            .body["entries"]
            .as_array()
            .unwrap()
            .clone()
    }

    pub async fn ask(&self, token: Option<&str>, body: Value) -> Exchange {
        let auth = token.map(bearer);
        self.send(
            Method::POST,
            "/openangel/permissions",
            auth.as_deref(),
            body,
        )
        .await
    }

    pub async fn decide(&self, request: &str, body: Value) -> Exchange {
        self.owner(Method::POST, &format!("/owner/requests/{request}"), body)
            .await
    }
}

pub fn in_query(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

pub fn destination(decision: Exchange) -> url::Url {
    url::Url::parse(&field(&decision.expect(200).body, "returnTo")).unwrap()
}

pub fn permission_from(destination: &url::Url) -> String {
    destination
        .query_pairs()
        .find(|(key, _)| key == "permission")
        .unwrap()
        .1
        .into_owned()
}
