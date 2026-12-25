use super::*;

pub struct Browser {
    http: Client,
    listen: SocketAddr,
    origin: String,
    cookies: Vec<(String, String)>,
}

impl Browser {
    pub fn new(http: Client, listen: SocketAddr, origin: &str) -> Self {
        Self {
            http,
            listen,
            origin: origin.into(),
            cookies: Vec::new(),
        }
    }

    pub fn fresh(&self) -> Self {
        Self::new(self.http.clone(), self.listen, &self.origin)
    }

    fn url(&self, route: &str) -> String {
        format!("http://{}/{route}", self.listen)
    }

    pub fn return_url(&self, handle: &str, permission: &str) -> Result<Url> {
        let mut url = Url::parse(&self.url("return"))?;
        url.query_pairs_mut()
            .append_pair("iss", &self.origin)
            .append_pair("request", handle)
            .append_pair("permission", permission);
        Ok(url)
    }

    pub async fn connect_response(&mut self) -> Result<Value> {
        let mut request = self.http.post(self.url("connect"));
        if let Some(cookies) = self.cookie_header() {
            request = request.header(header::COOKIE, cookies);
        }
        let response = request.send().await.map_err(company_call)?;
        let cookies = response
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .map(|value| value.to_str().map(str::to_owned))
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|_| Finding::Cookie)?;
        let body = company_json(response).await?;
        if body["outcome"] == "started" && !cookies.iter().any(|cookie| usable_cookie(cookie)) {
            return Err(Finding::Cookie.into());
        }
        for cookie in cookies {
            if let Some((name, value)) = cookie
                .split(';')
                .next()
                .and_then(|pair| pair.trim().split_once('='))
            {
                self.cookies.retain(|(key, _)| key != name);
                self.cookies.push((name.into(), value.into()));
            }
        }
        Ok(body)
    }

    fn cookie_header(&self) -> Option<String> {
        (!self.cookies.is_empty()).then(|| {
            self.cookies
                .iter()
                .map(|(key, value)| format!("{key}={value}"))
                .collect::<Vec<_>>()
                .join("; ")
        })
    }

    pub async fn connect(&mut self) -> Result<String> {
        let body = self.connect_response().await?;
        check_outcome(&body, CompanyRoute::Connect, Outcome::Started)?;
        let go_to = body["goTo"].as_str().ok_or(Finding::GoTo)?;
        let prefix = format!("{}{CONNECT_PATH}", self.origin);
        go_to
            .strip_prefix(&prefix)
            .filter(|value| identifier(value))
            .map(str::to_owned)
            .ok_or_else(|| Finding::GoTo.into())
    }

    pub async fn return_response(&self, url: Url, same_browser: bool) -> Result<Value> {
        let cookies = same_browser.then(|| self.cookie_header()).flatten();
        self.return_with_cookie(url, cookies.as_deref()).await
    }

    pub async fn return_with_cookie(&self, url: Url, cookie: Option<&str>) -> Result<Value> {
        if url.origin() != Url::parse(&self.url("return"))?.origin() || url.path() != "/return" {
            return Err(crate::error::FixtureError::new(
                "fixture return address does not match the company listener",
            )
            .into());
        }
        let mut request = self.http.get(url);
        if let Some(cookie) = cookie {
            request = request.header(header::COOKIE, cookie);
        }
        company_json(request.send().await.map_err(company_call)?).await
    }

    pub fn foreign_cookie(&self) -> String {
        let mut name = "foreign".to_owned();
        while self.cookies.iter().any(|(key, _)| *key == name) {
            name.push('_');
        }
        format!("{name}=foreign")
    }

    pub fn forged_cookie(&self) -> Option<String> {
        let cookies: Vec<_> = self
            .cookies
            .iter()
            .map(|(name, value)| format!("{name}={value}_forged"))
            .collect();
        (!cookies.is_empty()).then(|| cookies.join("; "))
    }

    pub async fn returned(&self, url: Url, same_browser: bool, expected: Outcome) -> Result<()> {
        check_outcome(
            &self.return_response(url, same_browser).await?,
            CompanyRoute::Return,
            expected,
        )
    }
}
