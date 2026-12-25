use std::{fs, net::TcpListener, process::Command};

use crate::error::{AgentRole, FixtureError, Result, field};
use chrono::{DateTime, TimeDelta, Utc};
use openangel_conformance::{Finding, Outcome, PERMISSION_PATH};
use reqwest::{Client, Method, Url};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    Args,
    fixture::{Company, FIRST, Terms, expect_json, http},
    personal::relay::Relay,
    process::{Process, reserve_address},
};

const ID: &str = "recipient-check";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AgentKind {
    KeepCurrent,
    ShortKeepCurrent,
    ShareOnce,
}

#[derive(Clone, Copy)]
pub enum Origin {
    Loopback,
    Named,
    Unspecified,
}

pub struct Real {
    pub company: Company,
    pub relay: Relay,
    personal: Option<Process>,
    _directory: TempDir,
    origin: String,
    http: Client,
    owner_token: String,
    permission: Option<String>,
    pub terms: Terms,
    kind: AgentKind,
    ask_by: Option<DateTime<Utc>>,
}

impl Real {
    pub async fn start(args: &Args, kind: AgentKind) -> Result<Self> {
        Self::with_origin(args, kind, Origin::Loopback).await
    }

    pub async fn with_origin(args: &Args, kind: AgentKind, company_origin: Origin) -> Result<Self> {
        let terms = match kind {
            AgentKind::KeepCurrent => Terms::default(),
            AgentKind::ShortKeepCurrent => Terms {
                lasts: 1800,
                stop: 3,
            },
            AgentKind::ShareOnce => Terms { lasts: 5, stop: 2 },
        };
        let directory = tempfile::tempdir_in(&args.work_dir)?;
        let personal_address = reserve_address()?;
        let listen = personal_address.local_addr()?;
        let origin = format!("http://{listen}");
        let http = http()?;
        let relay = Relay::start(http.clone(), origin.clone()).await?;
        let mut command = Command::new(&args.agent);
        command
            .env_remove("OA_FACTS_PATH")
            .env("OPENANGEL_TEST_ACTIONS", "1")
            .args(["serve", "--listen"])
            .arg(listen.to_string())
            .args(["--origin", &relay.origin])
            .arg("--data-dir")
            .arg(directory.path().join("personal"));
        drop(personal_address);
        let mut personal = Process::start(command, AgentRole::Personal)?;
        personal
            .ready(&http, &format!("{origin}{PERMISSION_PATH}/probe"), 401)
            .await
            .map_err(|error| FixtureError::new(format!("personal agent: {error}")))?;
        let owner = fs::read_to_string(directory.path().join("personal/owner-token"))?
            .trim()
            .to_owned();
        let (company_address, secret) = register(&http, &origin, &owner).await?;
        let company_origin = match company_origin {
            Origin::Loopback => relay.origin.clone(),
            Origin::Named => relay.origin.replace("127.0.0.1", "localhost"),
            Origin::Unspecified => relay.origin.replace("127.0.0.1", "0.0.0.0"),
        };
        let company = Company::start(
            args,
            &directory,
            company_address,
            &company_origin,
            ID,
            &secret,
            terms,
        )
        .await?;
        Ok(Self {
            company,
            relay,
            personal: Some(personal),
            _directory: directory,
            origin,
            http,
            owner_token: owner,
            permission: None,
            terms,
            kind,
            ask_by: None,
        })
    }

    pub async fn request(&self, handle: &str) -> Result<Value> {
        self.owner_request(Method::GET, handle, Value::Null).await
    }

    pub async fn decide(&self, handle: &str, share: bool) -> Result<Url> {
        let mode = match self.kind {
            AgentKind::ShareOnce => "shareOnce",
            _ => "keepCurrent",
        };
        let decision = if share {
            json!({"decision":"share","mode":mode,"text":FIRST})
        } else {
            json!({"decision":"doNotShare"})
        };
        let reply = self.owner_request(Method::POST, handle, decision).await?;
        Ok(Url::parse(field(&reply, "returnTo")?)?)
    }

    pub fn permission_from(url: &Url) -> Result<String> {
        url.query_pairs()
            .find(|(key, _)| key == "permission")
            .map(|(_, value)| value.into_owned())
            .ok_or_else(|| FixtureError::new("owner return had no permission").into())
    }

    pub fn remember_permission(&mut self, url: &Url) -> Result<()> {
        self.permission = Some(Self::permission_from(url)?);
        Ok(())
    }

    pub fn permission(&self) -> Result<&str> {
        self.permission
            .as_deref()
            .ok_or_else(|| FixtureError::new("fixture has no permission").into())
    }

    pub async fn share(&mut self) -> Result<()> {
        let handle = self.company.browser.connect().await?;
        let result = self.decide(&handle, true).await?;
        self.remember_permission(&result)?;
        self.company
            .browser
            .returned(result, true, Outcome::Connected)
            .await?;
        if self.kind == AgentKind::ShareOnce {
            let history = self.history("version").await?;
            let approved: DateTime<Utc> = field(
                history
                    .first()
                    .ok_or_else(|| FixtureError::new("missing version history"))?,
                "at",
            )?
            .parse()?;
            self.ask_by = Some(approved + TimeDelta::seconds(self.terms.lasts));
        }
        Ok(())
    }

    pub async fn stop_personal(&mut self) -> Result<()> {
        self.relay.stop().await;
        self.personal
            .take()
            .ok_or_else(|| FixtureError::new("personal agent already stopped"))?
            .stop()
            .await
    }

    async fn owner_request(&self, method: Method, handle: &str, data: Value) -> Result<Value> {
        let response = self
            .owner_call(method, &format!("/owner/requests/{handle}"), data)
            .await?;
        if response.status() == 404 {
            return Err(Finding::GoTo.into());
        }
        expect_json(response, 200).await
    }

    async fn owner(&self, method: Method, path: &str, data: Value, status: u16) -> Result<Value> {
        expect_json(self.owner_call(method, path, data).await?, status).await
    }

    async fn owner_call(
        &self,
        method: Method,
        path: &str,
        data: Value,
    ) -> Result<reqwest::Response> {
        let mut request = self
            .http
            .request(method, format!("{}{path}", self.origin))
            .bearer_auth(&self.owner_token);
        if !data.is_null() {
            request = request.json(&data);
        }
        Ok(request.send().await?)
    }

    pub async fn change_answer(&self, text: Option<&str>) -> Result<()> {
        let path = format!("/owner/answers/{}", self.permission()?);
        if let Some(text) = text {
            self.owner(Method::POST, &path, json!({"text":text}), 200)
                .await?;
        } else {
            self.owner(Method::DELETE, &path, Value::Null, 204).await?;
        }
        Ok(())
    }

    pub async fn revoke(&self) -> Result<()> {
        self.owner(
            Method::DELETE,
            &format!("/owner/permissions/{}", self.permission()?),
            Value::Null,
            204,
        )
        .await?;
        Ok(())
    }

    async fn history(&self, kind: &str) -> Result<Vec<Value>> {
        let page = self
            .owner(Method::GET, "/owner/history", Value::Null, 200)
            .await?;
        if page.get("after") != Some(&Value::Null) {
            return Err(FixtureError::new("unexpected additional history page in fixture").into());
        }
        let permission = self.permission()?;
        Ok(page["entries"]
            .as_array()
            .ok_or_else(|| FixtureError::new("missing owner history events"))?
            .iter()
            .filter(|event| event["kind"] == kind && event["permission"] == permission)
            .cloned()
            .collect())
    }

    pub async fn reads(&self) -> Result<Vec<Value>> {
        self.history("read").await
    }

    pub fn ask_by(&self) -> Result<DateTime<Utc>> {
        self.ask_by
            .ok_or_else(|| FixtureError::new("missing share-once deadline").into())
    }
}

async fn register(http: &Client, origin: &str, owner: &str) -> Result<(TcpListener, String)> {
    let reservation = reserve_address()?;
    let listen = reservation.local_addr()?;
    let response = http.post(format!("{origin}/owner/clients"))
        .bearer_auth(owner)
        .json(&json!({"clientId":ID,"name":"Recipient check","returnAddress":format!("http://{listen}/return")}))
        .send().await?;
    let registered = expect_json(response, 201).await?;
    Ok((reservation, field(&registered, "clientSecret")?.into()))
}

#[tokio::test]
async fn registration_reserves_the_company_return_address() -> Result<()> {
    use axum::{Json, Router, http::StatusCode, routing::post};
    use std::io::ErrorKind;

    async fn compete(Json(request): Json<Value>) -> (StatusCode, Json<Value>) {
        let url = Url::parse(request["returnAddress"].as_str().unwrap()).unwrap();
        let address = url.socket_addrs(|| None).unwrap()[0];
        let occupied =
            TcpListener::bind(address).is_err_and(|error| error.kind() == ErrorKind::AddrInUse);
        if occupied {
            (StatusCode::CREATED, Json(json!({"clientSecret":"fixture"})))
        } else {
            (
                StatusCode::CONFLICT,
                Json(json!({"error":"unreserved port"})),
            )
        }
    }

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let origin = format!("http://{}", listener.local_addr()?);
    let app = Router::new().route("/owner/clients", post(compete));
    let server = tokio::spawn(async move { axum::serve(listener, app).await });
    let registered = register(&http()?, &origin, "owner").await;
    server.abort();
    let (reservation, _) = registered?;
    assert_eq!(
        TcpListener::bind(reservation.local_addr()?)
            .unwrap_err()
            .kind(),
        ErrorKind::AddrInUse
    );
    Ok(())
}
