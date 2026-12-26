use serde::{Deserialize, Serialize};

use crate::{
    domain::*,
    store::{Event, HistoryPage},
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RegistrationView<'a> {
    pub(crate) client_id: &'a str,
    pub(crate) client_secret: String,
}

#[derive(Serialize)]
struct CompanyView<'a> {
    id: &'a str,
    name: &'a str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PermissionView<'a> {
    id: &'a str,
    client: CompanyView<'a>,
    #[serde(flatten)]
    details: DetailsView<'a>,
    mode: ModeView,
    ask_by: Option<Timestamp>,
    status: Status,
}

impl<'a> PermissionView<'a> {
    pub(crate) fn new(permission: &'a Permission, now: Timestamp) -> Self {
        Self {
            id: permission.id.as_str(),
            client: CompanyView {
                id: permission.request.company.id.as_str(),
                name: permission.request.company.name.as_str(),
            },
            details: DetailsView::new(&permission.request.details),
            mode: permission.sharing().into(),
            ask_by: permission.ask_by,
            status: permission.status(now),
        }
    }
}

#[derive(Serialize)]
pub(crate) struct PermissionList<'a> {
    pub(crate) permissions: Vec<PermissionView<'a>>,
}

#[derive(Serialize)]
pub(crate) struct Notes {
    pub(crate) notes: Vec<NoteView>,
}

#[derive(Serialize)]
pub(crate) struct Versions {
    pub(crate) versions: Vec<VersionView>,
}

#[derive(Serialize)]
pub(crate) struct Revision {
    pub(crate) version: VersionNumber,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RequestView<'a> {
    client: CompanyView<'a>,
    #[serde(flatten)]
    details: DetailsView<'a>,
    decide_by: Timestamp,
}

impl<'a> RequestView<'a> {
    pub(crate) fn new(request: &'a Request) -> Self {
        Self {
            client: CompanyView {
                id: request.company.id.as_str(),
                name: request.company.name.as_str(),
            },
            details: DetailsView::new(&request.details),
            decide_by: request.decide_by,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DecisionView<'a> {
    pub(crate) return_to: &'a str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DetailsView<'a> {
    question: &'a str,
    purpose: &'a str,
    account: &'a str,
    lasts_seconds: i64,
    stop_within_seconds: i64,
}

impl<'a> DetailsView<'a> {
    fn new(details: &'a RequestDetails) -> Self {
        Self {
            question: details.question.as_str(),
            purpose: details.purpose.as_str(),
            account: details.account.as_str(),
            lasts_seconds: details.terms.lasts.duration().num_seconds(),
            stop_within_seconds: details.terms.stop_within.duration().num_seconds(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ModeView {
    ShareOnce,
    KeepCurrent,
    KeepCurrentUnseen,
}

impl From<Sharing> for ModeView {
    fn from(value: Sharing) -> Self {
        match value {
            Sharing::ShareOnce => Self::ShareOnce,
            Sharing::KeepCurrent => Self::KeepCurrent,
            Sharing::KeepCurrentUnseen => Self::KeepCurrentUnseen,
        }
    }
}

impl From<ModeView> for Sharing {
    fn from(value: ModeView) -> Self {
        match value {
            ModeView::ShareOnce => Self::ShareOnce,
            ModeView::KeepCurrent => Self::KeepCurrent,
            ModeView::KeepCurrentUnseen => Self::KeepCurrentUnseen,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NoteView {
    created_at: Timestamp,
    id: String,
    text: String,
}

impl From<PrivateNote> for NoteView {
    fn from(note: PrivateNote) -> Self {
        Self {
            created_at: note.created_at,
            id: note.id,
            text: note.text,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct VersionView {
    author: &'static str,
    effective_at: Timestamp,
    text: AnswerText,
    version: VersionNumber,
}

impl From<Version> for VersionView {
    fn from(version: Version) -> Self {
        Self {
            author: version.author.as_str(),
            effective_at: version.effective_at,
            text: version.text,
            version: version.version,
        }
    }
}

#[derive(Serialize)]
pub(crate) struct HistoryView<'a> {
    after: Option<i64>,
    entries: Vec<EntryView<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EntryView<'a> {
    row: i64,
    at: Timestamp,
    client_id: &'a str,
    client_name: &'a str,
    permission: Option<&'a str>,
    request: &'a str,
    #[serde(flatten)]
    event: EventView<'a>,
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum EventView<'a> {
    Requested {
        #[serde(flatten)]
        details: DetailsView<'a>,
        decide_by: Timestamp,
    },
    Shared {
        mode: ModeView,
    },
    NotShared,
    DecisionLost,
    RequestExpired,
    RequestReplaced {
        by: &'a str,
    },
    Read {
        version: Option<VersionNumber>,
        received: Option<VersionNumber>,
        highest_received: VersionNumber,
    },
    Version {
        version: VersionNumber,
        text: &'a str,
        author: &'static str,
    },
    SetAside,
    Held {
        id: &'a str,
        text: &'a str,
        reason: crate::domain::HoldReason,
    },
    HeldSent {
        id: &'a str,
        version: VersionNumber,
    },
    HeldDropped {
        id: &'a str,
    },
    HeldDiscarded {
        id: &'a str,
    },
    Revoked,
    Replaced {
        by: &'a str,
    },
    Expired,
    UnreadRemoved,
}

impl<'a> HistoryView<'a> {
    pub(crate) fn new(page: &'a HistoryPage) -> Self {
        let entries = page
            .entries
            .iter()
            .map(|entry| EntryView {
                row: entry.row,
                at: entry.at,
                client_id: entry.client_id.as_str(),
                client_name: entry.client_name.as_str(),
                permission: entry.permission.as_ref().map(PermissionId::as_str),
                request: entry.request.as_str(),
                event: EventView::from(&entry.event),
            })
            .collect();
        Self {
            after: page.after,
            entries,
        }
    }
}

impl<'a> From<&'a Event> for EventView<'a> {
    fn from(event: &'a Event) -> Self {
        match event {
            Event::Requested { details, decide_by } => Self::Requested {
                details: DetailsView::new(details),
                decide_by: *decide_by,
            },
            Event::Shared { mode } => Self::Shared {
                mode: (*mode).into(),
            },
            Event::NotShared => Self::NotShared,
            Event::DecisionLost => Self::DecisionLost,
            Event::RequestExpired => Self::RequestExpired,
            Event::RequestReplaced { by } => Self::RequestReplaced { by: by.as_str() },
            Event::Read {
                version,
                received,
                highest_received,
            } => Self::Read {
                version: *version,
                received: *received,
                highest_received: *highest_received,
            },
            Event::Version {
                version,
                text,
                author,
            } => Self::Version {
                version: *version,
                text: text.as_str(),
                author: author.as_str(),
            },
            Event::SetAside => Self::SetAside,
            Event::Held { id, text, reason } => Self::Held {
                id,
                text: text.as_str(),
                reason: *reason,
            },
            Event::HeldSent { id, version } => Self::HeldSent {
                id,
                version: *version,
            },
            Event::HeldDropped { id } => Self::HeldDropped { id },
            Event::HeldDiscarded { id } => Self::HeldDiscarded { id },
            Event::Revoked => Self::Revoked,
            Event::Replaced { by } => Self::Replaced { by: by.as_str() },
            Event::Expired => Self::Expired,
            Event::UnreadRemoved => Self::UnreadRemoved,
        }
    }
}
