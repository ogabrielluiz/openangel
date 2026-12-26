use std::{str::FromStr, sync::Arc};

use url::{Host, Url};

#[derive(Clone)]
pub struct Origin(Url);

impl FromStr for Origin {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let error = "The agent origin must be HTTPS, or HTTP on a loopback address, with no path.";
        let url = web_address(value).ok_or(error)?;
        (url.path() == "/").then_some(Self(url)).ok_or(error)
    }
}

impl Origin {
    pub(crate) fn is_loopback(&self) -> bool {
        loopback(&self.0)
    }

    pub(crate) fn url(&self) -> &Url {
        &self.0
    }

    /// The one form of this origin. A company compares it character by character.
    pub(crate) fn issuer(&self) -> Arc<str> {
        Arc::from(self.0.origin().ascii_serialization())
    }
}

#[derive(Clone)]
pub struct DraftEndpoint(Url);

impl FromStr for DraftEndpoint {
    type Err = &'static str;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let error = "The draft endpoint must use plain HTTP on a loopback IP, with no credentials, query, or fragment, because your notes go there.";
        let mut endpoint = web_address(raw)
            .filter(|url| url.scheme() == "http")
            .ok_or(error)?;
        let mut path = endpoint.path().trim_end_matches('/').to_owned();
        path.push_str("/chat/completions");
        endpoint.set_path(&path);
        Ok(Self(endpoint))
    }
}

impl DraftEndpoint {
    pub(crate) fn into_url(self) -> Url {
        self.0
    }
}

fn web_address(raw: &str) -> Option<Url> {
    let (scheme, location) = raw.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let authority = location.split(['/', '?', '#']).next()?;
    if authority.is_empty() || authority.contains(['@', '\\']) {
        return None;
    }
    let url = Url::parse(raw).ok()?;
    url.host()?;
    ((url.scheme() == "https" || (url.scheme() == "http" && loopback(&url)))
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none())
    .then_some(url)
}

fn loopback(url: &Url) -> bool {
    match url.host() {
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        _ => false,
    }
}
