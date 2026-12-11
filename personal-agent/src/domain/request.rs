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

    pub(crate) fn destination(
        mut self,
        request: &RequestId,
        permission: Option<&PermissionId>,
    ) -> Url {
        let mut query = self.0.query_pairs_mut();
        query.append_pair("request", request.as_str());
        if let Some(permission) = permission {
            query.append_pair("permission", permission.as_str());
        }
        drop(query);
        self.0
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
    Received(VersionNumber),
}
