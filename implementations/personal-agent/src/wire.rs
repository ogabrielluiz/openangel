pub(crate) mod owner;

use serde::Serialize;

use crate::domain::{AccessToken, Permission, ReadAnswer, Status, Timestamp, VersionNumber};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PermissionResponse<'a> {
    status: Status,
    question: &'a str,
    purpose: &'a str,
    ask_by: Option<Timestamp>,
    answer: Option<AnswerResponse<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AnswerResponse<'a> {
    text: &'a str,
    version: VersionNumber,
    use_by: Timestamp,
}

impl<'a> PermissionResponse<'a> {
    pub(crate) fn new(
        permission: &'a Permission,
        status: Status,
        answer: Option<&'a ReadAnswer>,
    ) -> Self {
        Self {
            status,
            question: permission.request.details.question.as_str(),
            purpose: permission.request.details.purpose.as_str(),
            ask_by: permission.ask_by,
            answer: answer.map(|answer| AnswerResponse {
                text: answer.text.as_str(),
                version: answer.version,
                use_by: answer.use_by,
            }),
        }
    }
}

#[cfg(feature = "request-retry")]
#[derive(Serialize)]
struct RequestOffer {
    openangel_request_profiles: [&'static str; 2],
    openangel_retry_prefix: String,
}

#[derive(Serialize)]
pub(crate) struct TokenResponse<'a> {
    access_token: &'a str,
    token_type: &'static str,
    expires_in: i64,
    #[cfg(feature = "request-retry")]
    #[serde(flatten)]
    offer: Option<RequestOffer>,
}

impl<'a> TokenResponse<'a> {
    pub(crate) fn new(token: &'a AccessToken, expires_in: i64) -> Self {
        Self {
            access_token: &token.0,
            token_type: "Bearer",
            expires_in,
            #[cfg(feature = "request-retry")]
            offer: None,
        }
    }

    #[cfg(feature = "request-retry")]
    pub(crate) fn with_request_profiles(mut self, prefix: String) -> Self {
        self.offer = Some(RequestOffer {
            openangel_request_profiles: ["plain-0.2", "retry-2"],
            openangel_retry_prefix: prefix,
        });
        self
    }
}

#[derive(Serialize)]
pub(crate) struct TokenProblem {
    pub(crate) error: &'static str,
}

#[derive(Serialize)]
pub(crate) struct Problem {
    #[serde(rename = "type")]
    pub(crate) kind: &'static str,
    pub(crate) title: &'static str,
    pub(crate) status: u16,
    pub(crate) detail: &'static str,
}
