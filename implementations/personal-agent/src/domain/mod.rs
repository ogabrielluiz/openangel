mod answer;
pub(crate) use answer::HoldReason;

mod default_ignorable;
mod draft;
pub(crate) use draft::{Approved, Draft, Exclusion, NoteIds, Preview, RefusedTexts, taken_out};
mod request;
mod sql;

pub(crate) use default_ignorable::holds_default_ignorable;
pub(crate) use request::*;

use chrono::{DateTime, TimeDelta, Utc};

pub(crate) type Timestamp = DateTime<Utc>;

#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub(crate) struct ClientId(String);

#[derive(Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub(crate) struct PermissionId(String);

#[derive(Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub(crate) struct RequestId(String);

#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct RegistrationId(String);

macro_rules! identifier {
    ($name:ident) => {
        impl $name {
            pub(crate) fn parse(raw: String) -> Option<Self> {
                (!raw.is_empty()
                    && raw.len() <= 128
                    && raw
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')))
                .then_some(Self(raw))
            }

            pub(crate) fn as_str(&self) -> &str {
                &self.0
            }
        }
    };
    ($name:ident, $prefix:literal) => {
        identifier!($name);

        impl $name {
            pub(crate) fn generated(suffix: String) -> Self {
                Self::parse(format!("{}{suffix}", $prefix))
                    .expect("ID source must produce a valid identifier")
            }
        }
    };
}

identifier!(ClientId, "c_");
identifier!(RegistrationId);
identifier!(PermissionId, "p_");
identifier!(RequestId, "r_");

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Sharing {
    ShareOnce,
    /// The person sees each new text before the company can read it.
    KeepCurrent,
    /// The company can read a new text before the person has seen it.
    KeepCurrentUnseen,
}

impl Sharing {
    pub(crate) fn ask_by(self, now: Timestamp, period: Period) -> Option<Timestamp> {
        match self {
            Self::ShareOnce => Some(now + period.duration()),
            Self::KeepCurrent | Self::KeepCurrentUnseen => None,
        }
    }

    pub(crate) fn sends_unseen(self) -> bool {
        matches!(self, Self::KeepCurrentUnseen)
    }
}

pub(crate) struct AccessToken(pub(crate) String);

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "String")]
pub(crate) struct Line(String);

impl Line {
    pub(crate) fn parse(raw: String) -> Option<Self> {
        let forbidden = |c: char| {
            c.is_control()
                || matches!(
                    c,
                    '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}' | '\u{2029}' |
                    '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
                )
        };
        (!raw.trim().is_empty() && !raw.chars().any(forbidden)).then_some(Self(raw))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Line {
    type Error = &'static str;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(raw).ok_or("Invalid line")
    }
}

macro_rules! limited_line {
    ($name:ident, $limit:literal $(, $forbidden:path)?) => {
        #[derive(Clone, serde::Serialize, serde::Deserialize)]
        #[serde(try_from = "String")]
        pub(crate) struct $name(Line);

        impl TryFrom<String> for $name {
            type Error = &'static str;

            fn try_from(raw: String) -> Result<Self, Self::Error> {
                Self::parse(raw).ok_or("Invalid line")
            }
        }

        impl $name {
            pub(crate) fn parse(raw: String) -> Option<Self> {
                if raw.chars().count() > $limit $(|| raw.chars().any($forbidden))? {
                    return None;
                }
                Line::parse(raw).map(Self)
            }

            pub(crate) fn as_str(&self) -> &str {
                self.0.as_str()
            }
        }
    };
}

limited_line!(Question, 500);
limited_line!(Purpose, 500);
limited_line!(Account, 200);
limited_line!(AnswerText, 1000, default_ignorable::default_ignorable);

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(try_from = "i64")]
pub(crate) struct Period(i64);

impl Period {
    pub(crate) const MAX_SECONDS: i64 = 30 * 86_400;

    fn from_seconds(seconds: i64) -> Option<Self> {
        (1..=Self::MAX_SECONDS)
            .contains(&seconds)
            .then_some(Self(seconds))
    }

    pub(crate) fn duration(self) -> TimeDelta {
        TimeDelta::seconds(self.0)
    }
}

impl serde::Serialize for Period {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_i64(self.0)
    }
}

impl TryFrom<i64> for Period {
    type Error = &'static str;

    fn try_from(seconds: i64) -> Result<Self, Self::Error> {
        Self::from_seconds(seconds).ok_or("Invalid period")
    }
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(crate) struct Terms {
    #[serde(rename = "lastsSeconds")]
    pub(crate) lasts: Period,
    #[serde(rename = "stopWithinSeconds")]
    pub(crate) stop_within: Period,
}

impl Terms {
    pub(crate) fn parse(lasts_seconds: i64, stop_within_seconds: i64) -> Option<Self> {
        Some(Self {
            lasts: Period::from_seconds(lasts_seconds)?,
            stop_within: Period::from_seconds(stop_within_seconds)?,
        })
    }

    pub(crate) fn use_by(self, now: Timestamp, ask_by: Option<Timestamp>) -> Timestamp {
        let stop_by = now + self.stop_within.duration();
        ask_by.map_or(stop_by, |ask_by| stop_by.min(ask_by))
    }
}

pub(crate) struct PrivateNote {
    pub(crate) id: String,
    pub(crate) text: String,
    pub(crate) created_at: Timestamp,
}

pub(crate) struct Company {
    pub(crate) id: ClientId,
    pub(crate) name: Line,
}

#[derive(Clone, Copy)]
pub(crate) enum ConnectionState {
    AwaitingFirstRead,
    Connected { highest_received: VersionNumber },
}

pub(crate) struct Permission {
    pub(crate) id: PermissionId,
    pub(crate) request: Request,
    pub(crate) connection: ConnectionState,
    pub(crate) highest_sent: VersionNumber,
    pub(crate) ask_by: Option<Timestamp>,
    pub(crate) sends_unseen: bool,
    /// Why a text waits for the person, if one does.
    pub(crate) waiting: Option<HoldReason>,
    pub(crate) expired_at: Option<Timestamp>,
    pub(crate) revocation: Option<Revocation>,
}

/// How a permission ended before its time.
#[derive(Clone)]
pub(crate) struct Revocation {
    pub(crate) at: Timestamp,
    /// The permission that a new yes put in its place. Without one, the person stopped sharing.
    pub(crate) replaced_by: Option<PermissionId>,
}

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Status {
    Active,
    Revoked,
    Expired,
}

#[derive(Clone, Copy)]
pub(crate) enum PermissionState {
    KeepingCurrent,
    SharedOnce(Timestamp),
    Stopped(Timestamp),
    Replaced(Timestamp),
    Ended(Timestamp),
}

impl Permission {
    pub(crate) fn state(&self, now: Timestamp) -> PermissionState {
        match (&self.revocation, self.ask_by) {
            (Some(revocation), _) if revocation.replaced_by.is_some() => {
                PermissionState::Replaced(revocation.at)
            }
            (Some(revocation), _) => PermissionState::Stopped(revocation.at),
            (None, Some(at)) if self.expired_at.is_some() || now >= at => {
                PermissionState::Ended(at)
            }
            (None, Some(at)) => PermissionState::SharedOnce(at),
            (None, None) => PermissionState::KeepingCurrent,
        }
    }

    pub(crate) fn status(&self, now: Timestamp) -> Status {
        match self.state(now) {
            PermissionState::Stopped(_) | PermissionState::Replaced(_) => Status::Revoked,
            PermissionState::Ended(_) => Status::Expired,
            PermissionState::KeepingCurrent | PermissionState::SharedOnce(_) => Status::Active,
        }
    }

    pub(crate) fn sharing(&self) -> Sharing {
        match self.ask_by {
            Some(_) => Sharing::ShareOnce,
            None if self.sends_unseen => Sharing::KeepCurrentUnseen,
            None => Sharing::KeepCurrent,
        }
    }
}

pub(crate) struct Version {
    pub(crate) version: VersionNumber,
    pub(crate) text: AnswerText,
    pub(crate) effective_at: Timestamp,
    pub(crate) author: Author,
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(into = "String", try_from = "String")]
pub(crate) enum Author {
    Person,
    PersonalAgent,
}

impl Author {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::PersonalAgent => "personalAgent",
        }
    }
}

impl From<Author> for String {
    fn from(author: Author) -> Self {
        author.as_str().to_owned()
    }
}

impl TryFrom<String> for Author {
    type Error = &'static str;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        [Self::Person, Self::PersonalAgent]
            .into_iter()
            .find(|author| author.as_str() == raw)
            .ok_or("Invalid author")
    }
}

pub(crate) struct ReadAnswer {
    pub(crate) text: AnswerText,
    pub(crate) version: VersionNumber,
    pub(crate) use_by: Timestamp,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub(crate) struct VersionNumber(pub(crate) u32);

impl VersionNumber {
    pub(crate) const ZERO: Self = Self(0);

    pub(crate) fn parse(raw: &str) -> Option<Self> {
        if !(1..=9).contains(&raw.len()) || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        raw.parse().ok().map(Self)
    }

    pub(crate) fn next(self) -> Option<Self> {
        self.0.checked_add(1).map(Self)
    }
}
