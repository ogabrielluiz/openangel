use super::NoteIds;
use serde::{Deserialize, Serialize};
use url::{Host, Url};

use super::*;

pub(crate) const DECISION_WINDOW: TimeDelta = TimeDelta::minutes(15);
pub(crate) const MAX_OPEN_REQUESTS: i64 = 5;

pub(crate) struct ReturnAddress(Url);

impl ReturnAddress {
    pub(crate) fn parse(raw: &str) -> Option<Self> {
        let url = Url::parse(raw).ok()?;
        let loopback = match url.host()? {
            Host::Domain(_) => false,
            Host::Ipv4(ip) => ip.is_loopback(),
            Host::Ipv6(ip) => ip.is_loopback(),
        };
        ((url.scheme() == "https" || (url.scheme() == "http" && loopback))
            && url.query().is_none()
            && url.fragment().is_none()
            && url.username().is_empty()
            && url.password().is_none())
        .then_some(Self(url))
    }

    pub(crate) fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

/// What the browser brings back to the company after a decision.
pub(crate) struct Return {
    pub(crate) company: Line,
    pub(crate) address: ReturnAddress,
    pub(crate) request: RequestId,
    pub(crate) permission: Option<PermissionId>,
}

impl Return {
    /// `issuer` is this agent. The company compares it with the agent that it asked.
    pub(crate) fn url(&self, issuer: &str) -> Url {
        let mut url = self.address.0.clone();
        let mut query = url.query_pairs_mut();
        query
            .append_pair("iss", issuer)
            .append_pair("request", self.request.as_str());
        if let Some(permission) = &self.permission {
            query.append_pair("permission", permission.as_str());
        }
        drop(query);
        url
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RequestDetails {
    pub(crate) question: Question,
    pub(crate) purpose: Purpose,
    pub(crate) account: Account,
    #[serde(flatten)]
    pub(crate) terms: Terms,
}

pub(crate) fn valid_request_text(question: &str, purpose: &str, account: &str) -> bool {
    ![question, purpose, account]
        .into_iter()
        .any(holds_default_ignorable)
}

pub(crate) struct Request {
    pub(crate) id: RequestId,
    pub(crate) company: Company,
    pub(crate) details: RequestDetails,
    pub(crate) decide_by: Timestamp,
}

impl Request {
    /// Rule 5: a yes replaces the older permission with the same topic. White space does not
    /// count, because a screen does not show every difference in it.
    pub(crate) fn topic(&self) -> String {
        let details = &self.details;
        let parts = [
            self.company.id.as_str(),
            details.account.as_str(),
            details.question.as_str(),
            details.purpose.as_str(),
        ];
        let parts = parts.map(|part| part.split_whitespace().collect::<String>());
        serde_json::to_string(&parts).expect("text serializes")
    }
}

pub(crate) enum Decision {
    Share {
        text: AnswerText,
        sharing: Sharing,
        source: Approval,
    },
    DoNotShare,
}

pub(crate) enum Approval {
    Draft {
        removed: Vec<Exclusion>,
        written_from: NoteIds,
        cited: NoteIds,
    },
    Typed,
}

pub(crate) enum ReadProof {
    Request(RequestId),
    /// `None` is a number too high for any version.
    Received(Option<VersionNumber>),
}

impl ReadProof {
    /// Reads a company's `received`, one or more ASCII digits.
    pub(crate) fn parse_received(raw: &str) -> Option<Self> {
        let is_number = !raw.is_empty() && raw.bytes().all(|byte| byte.is_ascii_digit());
        is_number.then(|| Self::Received(raw.parse().ok().map(VersionNumber)))
    }
}
