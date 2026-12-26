use crate::Step;
use clap::ValueEnum;

macro_rules! values {
    ($kind:ident: $( $(#[$attr:meta])* $value:ident),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum, serde::Serialize, serde::Deserialize)]
        pub enum $kind { $($(#[$attr])* $value),+ }
    };
}

values! { SingleCase: Initial, Connect, Declined, Connected, WrongHandle, ReturnTwice, SwappedPermission, Reconnect, ReconnectFailed, ConnectAfterOver, RestartAttempt, RepeatRead, NewVersion, Unreachable, SetAside, Reshare, Revocation, StopsReading, RestartRevoked, UseBy, OfflineUseBy, ShareOnce, Received, ReceivedAfterRestart, LowerVersion, ChangedText, SlowReply, RevokedTraffic, TerminalExpiry, RestartActive, RestartCleared, RevokedWithAnswer, AskNoRedirect, FirstReadBroken, OneReadAtATime, FirstReadEmpty, ExpiredOnArrival, LowerAfterDeletion, ExpiredWithAnswer, TokenRefused, RestartExpired, #[value(name = "read-404")] Read404 }
values! { NewTokenCase: Read401Recovers, Read401Twice }
values! { NoRedirectCase: CrossTokenRedirect, CrossReadRedirect }
values! { AskNewTokenCase: Ask401Recovers, Ask401Twice, First401Recovers, First401Twice }
values! { AttemptDeadlineCase: PastDecision, BrowserDeadline, WaitingDeadline, LateReturnReply, LateSyncReply }
values! { BeforeAskedCase: StartupSilence, IdleSilence }
values! { AlreadyConnectedCase: ConnectActive }
values! { UnknownMembersCase: ReplyExtraMembers, OtherMediaType }
values! { OtherBrowserCase: NoCookie, ForeignCookie, ForgedCookie, SecondBrowserReplacesAttempt }
values! { WaitingOverCase: WaitingAfterRevoked }
values! { FirstReadWaitsCase: ImmediateFirstFailure, SlowFirstFailure }
values! { ConnectedWithoutAnswerCase: ConnectCleared, ConnectClockExpired }
values! { RefusedOriginCase: LocalhostOrigin, UnspecifiedOrigin }
values! { SlowTokenCase: SlowToken, AskAfterTokenTimeout }
values! { SameOriginRedirectCase: SameTokenRedirect, SameAskRedirect, SameReadRedirect }
values! { SlowBodyCase: DrippedRead }
values! { PermissiveLineCase: AstralLimit, CombiningLimit, ZeroWidthSpace, OtherQuestionAndPurpose }
values! { IdentifierSizeCase: AskHandle128, AskHandle129, AskExtraId128, AskExtraId129, ReturnIds128, ReturnHandle129, ReturnPermission129 }
values! { Deadline401Case: LateUnauthorized }
values! { WrongAgentCase: MissingIss, OtherIss, IssWithSlash, DuplicateIss }
values! { MalformedReturnCase: DuplicateRequest, DuplicatePermission, EmptyPermission, BadPermission, BadReturnRequest, MissingReturnRequest, ExtraReturnMembers }
values! { AskUnusableCase: Ask400, Ask429, Ask500, AskBadHandle, AskBadTime, AskNotJson, AskMissingHandle, AskMissingDeadline, AskSlow }
values! { FirstReadRefusedCase: First404Immediate, First404AfterWait }
values! { ReplyCase: MissingPermission, ServerError, InvalidJson, MissingAnswer, ArrayBody, WrongStatus, AnswerString, UseAfterAsk, ZeroVersion, NegativeVersion, FractionVersion, StringVersion, Tomorrow, OffsetTime, BooleanText, LongText, LongCombiningText, MissingQuestion, MissingPurpose, MissingAskBy, MissingStatus, MissingText, MissingVersion, MissingUseBy, EmptyText, LineFeed, CarriageReturn, VerticalTab, FormFeed, NextLine, LineSeparator, ParagraphSeparator, Tab, Nul, RightOverride, Spaces, ArabicLetterMark, LeftMark, RightMark, LeftEmbedding, RightEmbedding, PopFormatting, LeftOverride, LeftIsolate, RightIsolate, FirstStrongIsolate, PopIsolate, UnitSeparator, Delete, LastC1, NonbreakingSpace, IdeographicSpace }

values! { FirstReadTerminalCase: FirstReadRevoked, FirstReadExpired }

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Case {
    FirstReadTerminal(FirstReadTerminalCase),
    Single(SingleCase),
    Reply(ReplyCase),
    Time(TimeField, TimeForm),
    NewToken(NewTokenCase),
    NoRedirect(NoRedirectCase),
    AskNewToken(AskNewTokenCase),
    AttemptDeadline(AttemptDeadlineCase),
    BeforeAsked(BeforeAskedCase),
    AlreadyConnected(AlreadyConnectedCase),
    UnknownMembers(UnknownMembersCase),
    OtherBrowser(OtherBrowserCase),
    WaitingOver(WaitingOverCase),
    FirstReadWaits(FirstReadWaitsCase),
    ConnectedWithoutAnswer(ConnectedWithoutAnswerCase),
    RefusedOrigin(RefusedOriginCase),
    SlowToken(SlowTokenCase),
    SameOriginRedirect(SameOriginRedirectCase),
    SlowBody(SlowBodyCase),
    PermissiveLine(PermissiveLineCase),
    IdentifierSize(IdentifierSizeCase),
    Deadline401(Deadline401Case),
    WrongAgent(WrongAgentCase),
    MalformedReturn(MalformedReturnCase),
    AskUnusable(AskUnusableCase),
    FirstReadRefused(FirstReadRefusedCase),
}

impl Case {
    pub fn all() -> impl Iterator<Item = Self> {
        Step::value_variants()
            .iter()
            .copied()
            .flat_map(Self::for_step)
    }

    pub fn parse(name: &str) -> Result<Self, String> {
        Self::all()
            .find(|case| case.name() == name)
            .ok_or_else(|| format!("unknown case {name}"))
    }

    pub fn for_step(step: Step) -> Vec<Self> {
        match step {
            Step::FirstReadTerminal => FirstReadTerminalCase::value_variants()
                .iter()
                .copied()
                .map(Self::FirstReadTerminal)
                .collect(),
            Step::ReconnectFailed => vec![Self::Single(SingleCase::ReconnectFailed)],
            Step::NewToken => NewTokenCase::value_variants()
                .iter()
                .copied()
                .map(Self::NewToken)
                .collect(),
            Step::NoRedirect => NoRedirectCase::value_variants()
                .iter()
                .copied()
                .map(Self::NoRedirect)
                .collect(),
            Step::AskNewToken => AskNewTokenCase::value_variants()
                .iter()
                .copied()
                .map(Self::AskNewToken)
                .collect(),
            Step::AttemptDeadline => AttemptDeadlineCase::value_variants()
                .iter()
                .copied()
                .map(Self::AttemptDeadline)
                .collect(),
            Step::BeforeAsked => BeforeAskedCase::value_variants()
                .iter()
                .copied()
                .map(Self::BeforeAsked)
                .collect(),
            Step::AlreadyConnected => AlreadyConnectedCase::value_variants()
                .iter()
                .copied()
                .map(Self::AlreadyConnected)
                .collect(),
            Step::UnknownMembers => UnknownMembersCase::value_variants()
                .iter()
                .copied()
                .map(Self::UnknownMembers)
                .collect(),
            Step::OtherBrowser => OtherBrowserCase::value_variants()
                .iter()
                .copied()
                .map(Self::OtherBrowser)
                .collect(),
            Step::WaitingOver => WaitingOverCase::value_variants()
                .iter()
                .copied()
                .map(Self::WaitingOver)
                .collect(),
            Step::FirstReadWaits => FirstReadWaitsCase::value_variants()
                .iter()
                .copied()
                .map(Self::FirstReadWaits)
                .collect(),
            Step::ConnectedWithoutAnswer => ConnectedWithoutAnswerCase::value_variants()
                .iter()
                .copied()
                .map(Self::ConnectedWithoutAnswer)
                .collect(),
            Step::RefusedOrigin => RefusedOriginCase::value_variants()
                .iter()
                .copied()
                .map(Self::RefusedOrigin)
                .collect(),
            Step::SlowToken => SlowTokenCase::value_variants()
                .iter()
                .copied()
                .map(Self::SlowToken)
                .collect(),
            Step::SameOriginRedirect => SameOriginRedirectCase::value_variants()
                .iter()
                .copied()
                .map(Self::SameOriginRedirect)
                .collect(),
            Step::SlowBody => SlowBodyCase::value_variants()
                .iter()
                .copied()
                .map(Self::SlowBody)
                .collect(),
            Step::PermissiveLine => PermissiveLineCase::value_variants()
                .iter()
                .copied()
                .map(Self::PermissiveLine)
                .collect(),
            Step::IdentifierSize => IdentifierSizeCase::value_variants()
                .iter()
                .copied()
                .map(Self::IdentifierSize)
                .collect(),
            Step::Deadline401 => Deadline401Case::value_variants()
                .iter()
                .copied()
                .map(Self::Deadline401)
                .collect(),
            Step::WrongAgent => WrongAgentCase::value_variants()
                .iter()
                .copied()
                .map(Self::WrongAgent)
                .collect(),
            Step::MalformedReturn => MalformedReturnCase::value_variants()
                .iter()
                .copied()
                .map(Self::MalformedReturn)
                .collect(),
            Step::AskUnusable => AskUnusableCase::value_variants()
                .iter()
                .copied()
                .map(Self::AskUnusable)
                .collect(),
            Step::FirstReadRefused => FirstReadRefusedCase::value_variants()
                .iter()
                .copied()
                .map(Self::FirstReadRefused)
                .collect(),
            Step::UseByForms => TimeForm::value_variants()
                .iter()
                .copied()
                .map(|form| Self::Time(TimeField::UseBy, form))
                .collect(),
            Step::AskByForms => TimeForm::value_variants()
                .iter()
                .copied()
                .map(|form| Self::Time(TimeField::AskBy, form))
                .collect(),
            Step::DecideByForms => TimeForm::value_variants()
                .iter()
                .copied()
                .map(|form| Self::Time(TimeField::DecideBy, form))
                .collect(),
            Step::UnusableReplies | Step::MissingMember | Step::EmptyText | Step::LineRule => {
                ReplyCase::value_variants()
                    .iter()
                    .copied()
                    .map(Self::Reply)
                    .filter(|case| case.step() == step)
                    .collect()
            }
            Step::Initial => vec![Self::Single(SingleCase::Initial)],
            Step::Connect => vec![Self::Single(SingleCase::Connect)],
            Step::Declined => vec![Self::Single(SingleCase::Declined)],
            Step::Connected => vec![Self::Single(SingleCase::Connected)],
            Step::WrongHandle => vec![Self::Single(SingleCase::WrongHandle)],
            Step::ReturnTwice => vec![Self::Single(SingleCase::ReturnTwice)],
            Step::SwappedPermission => vec![Self::Single(SingleCase::SwappedPermission)],
            Step::Reconnect => vec![Self::Single(SingleCase::Reconnect)],
            Step::ConnectAfterOver => vec![Self::Single(SingleCase::ConnectAfterOver)],
            Step::RestartAttempt => vec![Self::Single(SingleCase::RestartAttempt)],
            Step::RepeatRead => vec![Self::Single(SingleCase::RepeatRead)],
            Step::NewVersion => vec![Self::Single(SingleCase::NewVersion)],
            Step::Unreachable => vec![Self::Single(SingleCase::Unreachable)],
            Step::SetAside => vec![Self::Single(SingleCase::SetAside)],
            Step::Reshare => vec![Self::Single(SingleCase::Reshare)],
            Step::Revocation => vec![Self::Single(SingleCase::Revocation)],
            Step::StopsReading => vec![Self::Single(SingleCase::StopsReading)],
            Step::RestartRevoked => vec![Self::Single(SingleCase::RestartRevoked)],
            Step::UseBy => vec![Self::Single(SingleCase::UseBy)],
            Step::OfflineUseBy => vec![Self::Single(SingleCase::OfflineUseBy)],
            Step::ShareOnce => vec![Self::Single(SingleCase::ShareOnce)],
            Step::Received => vec![Self::Single(SingleCase::Received)],
            Step::ReceivedAfterRestart => vec![Self::Single(SingleCase::ReceivedAfterRestart)],
            Step::LowerVersion => vec![Self::Single(SingleCase::LowerVersion)],
            Step::ChangedText => vec![Self::Single(SingleCase::ChangedText)],
            Step::SlowReply => vec![Self::Single(SingleCase::SlowReply)],
            Step::RevokedTraffic => vec![Self::Single(SingleCase::RevokedTraffic)],
            Step::TerminalExpiry => vec![Self::Single(SingleCase::TerminalExpiry)],
            Step::RestartActive => vec![Self::Single(SingleCase::RestartActive)],
            Step::RestartCleared => vec![Self::Single(SingleCase::RestartCleared)],
            Step::RevokedWithAnswer => vec![Self::Single(SingleCase::RevokedWithAnswer)],
            Step::AskNoRedirect => vec![Self::Single(SingleCase::AskNoRedirect)],
            Step::FirstReadBroken => vec![Self::Single(SingleCase::FirstReadBroken)],
            Step::OneReadAtATime => vec![Self::Single(SingleCase::OneReadAtATime)],
            Step::FirstReadEmpty => vec![Self::Single(SingleCase::FirstReadEmpty)],
            Step::ExpiredOnArrival => vec![Self::Single(SingleCase::ExpiredOnArrival)],
            Step::LowerAfterDeletion => vec![Self::Single(SingleCase::LowerAfterDeletion)],
            Step::ExpiredWithAnswer => vec![Self::Single(SingleCase::ExpiredWithAnswer)],
            Step::TokenRefused => vec![Self::Single(SingleCase::TokenRefused)],
            Step::RestartExpired => vec![Self::Single(SingleCase::RestartExpired)],
            Step::Read404 => vec![Self::Single(SingleCase::Read404)],
        }
    }

    pub fn step(self) -> Step {
        match self {
            Self::FirstReadTerminal(_) => Step::FirstReadTerminal,
            Self::NewToken(..) => Step::NewToken,
            Self::NoRedirect(..) => Step::NoRedirect,
            Self::AskNewToken(..) => Step::AskNewToken,
            Self::AttemptDeadline(..) => Step::AttemptDeadline,
            Self::BeforeAsked(..) => Step::BeforeAsked,
            Self::AlreadyConnected(..) => Step::AlreadyConnected,
            Self::UnknownMembers(..) => Step::UnknownMembers,
            Self::OtherBrowser(..) => Step::OtherBrowser,
            Self::WaitingOver(..) => Step::WaitingOver,
            Self::FirstReadWaits(..) => Step::FirstReadWaits,
            Self::ConnectedWithoutAnswer(..) => Step::ConnectedWithoutAnswer,
            Self::RefusedOrigin(..) => Step::RefusedOrigin,
            Self::SlowToken(..) => Step::SlowToken,
            Self::SameOriginRedirect(..) => Step::SameOriginRedirect,
            Self::SlowBody(..) => Step::SlowBody,
            Self::PermissiveLine(..) => Step::PermissiveLine,
            Self::IdentifierSize(..) => Step::IdentifierSize,
            Self::Deadline401(..) => Step::Deadline401,
            Self::WrongAgent(..) => Step::WrongAgent,
            Self::MalformedReturn(..) => Step::MalformedReturn,
            Self::AskUnusable(..) => Step::AskUnusable,
            Self::FirstReadRefused(..) => Step::FirstReadRefused,
            Self::Time(TimeField::UseBy, _) => Step::UseByForms,
            Self::Time(TimeField::AskBy, _) => Step::AskByForms,
            Self::Time(TimeField::DecideBy, _) => Step::DecideByForms,
            Self::Single(case) => match case {
                SingleCase::Initial => Step::Initial,
                SingleCase::Connect => Step::Connect,
                SingleCase::Declined => Step::Declined,
                SingleCase::Connected => Step::Connected,
                SingleCase::WrongHandle => Step::WrongHandle,
                SingleCase::ReturnTwice => Step::ReturnTwice,
                SingleCase::SwappedPermission => Step::SwappedPermission,
                SingleCase::Reconnect => Step::Reconnect,
                SingleCase::ReconnectFailed => Step::ReconnectFailed,
                SingleCase::ConnectAfterOver => Step::ConnectAfterOver,
                SingleCase::RestartAttempt => Step::RestartAttempt,
                SingleCase::RepeatRead => Step::RepeatRead,
                SingleCase::NewVersion => Step::NewVersion,
                SingleCase::Unreachable => Step::Unreachable,
                SingleCase::SetAside => Step::SetAside,
                SingleCase::Reshare => Step::Reshare,
                SingleCase::Revocation => Step::Revocation,
                SingleCase::StopsReading => Step::StopsReading,
                SingleCase::RestartRevoked => Step::RestartRevoked,
                SingleCase::UseBy => Step::UseBy,
                SingleCase::OfflineUseBy => Step::OfflineUseBy,
                SingleCase::ShareOnce => Step::ShareOnce,
                SingleCase::Received => Step::Received,
                SingleCase::ReceivedAfterRestart => Step::ReceivedAfterRestart,
                SingleCase::LowerVersion => Step::LowerVersion,
                SingleCase::ChangedText => Step::ChangedText,
                SingleCase::SlowReply => Step::SlowReply,
                SingleCase::RevokedTraffic => Step::RevokedTraffic,
                SingleCase::TerminalExpiry => Step::TerminalExpiry,
                SingleCase::RestartActive => Step::RestartActive,
                SingleCase::RestartCleared => Step::RestartCleared,
                SingleCase::RevokedWithAnswer => Step::RevokedWithAnswer,
                SingleCase::AskNoRedirect => Step::AskNoRedirect,
                SingleCase::FirstReadBroken => Step::FirstReadBroken,
                SingleCase::OneReadAtATime => Step::OneReadAtATime,
                SingleCase::FirstReadEmpty => Step::FirstReadEmpty,
                SingleCase::ExpiredOnArrival => Step::ExpiredOnArrival,
                SingleCase::LowerAfterDeletion => Step::LowerAfterDeletion,
                SingleCase::ExpiredWithAnswer => Step::ExpiredWithAnswer,
                SingleCase::TokenRefused => Step::TokenRefused,
                SingleCase::RestartExpired => Step::RestartExpired,
                SingleCase::Read404 => Step::Read404,
            },
            Self::Reply(case) => match case {
                ReplyCase::MissingPermission => Step::UnusableReplies,
                ReplyCase::ServerError => Step::UnusableReplies,
                ReplyCase::InvalidJson => Step::UnusableReplies,
                ReplyCase::MissingAnswer => Step::UnusableReplies,
                ReplyCase::ArrayBody => Step::UnusableReplies,
                ReplyCase::WrongStatus => Step::UnusableReplies,
                ReplyCase::AnswerString => Step::UnusableReplies,
                ReplyCase::UseAfterAsk => Step::UnusableReplies,
                ReplyCase::ZeroVersion => Step::UnusableReplies,
                ReplyCase::NegativeVersion => Step::UnusableReplies,
                ReplyCase::FractionVersion => Step::UnusableReplies,
                ReplyCase::StringVersion => Step::UnusableReplies,
                ReplyCase::Tomorrow => Step::UnusableReplies,
                ReplyCase::OffsetTime => Step::UnusableReplies,
                ReplyCase::BooleanText => Step::UnusableReplies,
                ReplyCase::LongText | ReplyCase::LongCombiningText => Step::UnusableReplies,
                ReplyCase::MissingQuestion => Step::MissingMember,
                ReplyCase::MissingPurpose => Step::MissingMember,
                ReplyCase::MissingAskBy => Step::MissingMember,
                ReplyCase::MissingStatus => Step::MissingMember,
                ReplyCase::MissingText => Step::MissingMember,
                ReplyCase::MissingVersion => Step::MissingMember,
                ReplyCase::MissingUseBy => Step::MissingMember,
                ReplyCase::EmptyText => Step::EmptyText,
                ReplyCase::LineFeed => Step::LineRule,
                ReplyCase::CarriageReturn => Step::LineRule,
                ReplyCase::VerticalTab => Step::LineRule,
                ReplyCase::FormFeed => Step::LineRule,
                ReplyCase::NextLine => Step::LineRule,
                ReplyCase::LineSeparator => Step::LineRule,
                ReplyCase::ParagraphSeparator => Step::LineRule,
                ReplyCase::Tab => Step::LineRule,
                ReplyCase::Nul => Step::LineRule,
                ReplyCase::RightOverride => Step::LineRule,
                ReplyCase::Spaces => Step::LineRule,
                ReplyCase::ArabicLetterMark => Step::LineRule,
                ReplyCase::LeftMark => Step::LineRule,
                ReplyCase::RightMark => Step::LineRule,
                ReplyCase::LeftEmbedding => Step::LineRule,
                ReplyCase::RightEmbedding => Step::LineRule,
                ReplyCase::PopFormatting => Step::LineRule,
                ReplyCase::LeftOverride => Step::LineRule,
                ReplyCase::LeftIsolate => Step::LineRule,
                ReplyCase::RightIsolate => Step::LineRule,
                ReplyCase::FirstStrongIsolate => Step::LineRule,
                ReplyCase::PopIsolate => Step::LineRule,
                ReplyCase::UnitSeparator => Step::LineRule,
                ReplyCase::Delete => Step::LineRule,
                ReplyCase::LastC1 => Step::LineRule,
                ReplyCase::NonbreakingSpace | ReplyCase::IdeographicSpace => Step::LineRule,
            },
        }
    }

    pub fn name(self) -> String {
        match self {
            Self::FirstReadTerminal(value) => name(value),
            Self::Single(value) => name(value),
            Self::Reply(value) => name(value),
            Self::Time(field, form) => format!("{}-{}", name(field), name(form)),
            Self::NewToken(value) => name(value),
            Self::NoRedirect(value) => name(value),
            Self::AskNewToken(value) => name(value),
            Self::AttemptDeadline(value) => name(value),
            Self::BeforeAsked(value) => name(value),
            Self::AlreadyConnected(value) => name(value),
            Self::UnknownMembers(value) => name(value),
            Self::OtherBrowser(value) => name(value),
            Self::WaitingOver(value) => name(value),
            Self::FirstReadWaits(value) => name(value),
            Self::ConnectedWithoutAnswer(value) => name(value),
            Self::RefusedOrigin(value) => name(value),
            Self::SlowToken(value) => name(value),
            Self::SameOriginRedirect(value) => name(value),
            Self::SlowBody(value) => name(value),
            Self::PermissiveLine(value) => name(value),
            Self::IdentifierSize(value) => name(value),
            Self::Deadline401(value) => name(value),
            Self::WrongAgent(value) => name(value),
            Self::MalformedReturn(value) => name(value),
            Self::AskUnusable(value) => name(value),
            Self::FirstReadRefused(value) => name(value),
        }
    }

    pub fn character(self) -> Option<char> {
        match self {
            Self::Reply(reply) => reply.character(),
            _ => None,
        }
    }
}

fn name(value: impl ValueEnum) -> String {
    value.to_possible_value().unwrap().get_name().into()
}
impl ReplyCase {
    pub fn character(self) -> Option<char> {
        match self {
            Self::LineFeed => Some('\n'),
            Self::CarriageReturn => Some('\r'),
            Self::VerticalTab => Some('\u{000b}'),
            Self::FormFeed => Some('\u{000c}'),
            Self::NextLine => Some('\u{0085}'),
            Self::LineSeparator => Some('\u{2028}'),
            Self::ParagraphSeparator => Some('\u{2029}'),
            Self::Tab => Some('\t'),
            Self::Nul => Some('\0'),
            Self::RightOverride => Some('\u{202e}'),
            Self::ArabicLetterMark => Some('\u{061c}'),
            Self::LeftMark => Some('\u{200e}'),
            Self::RightMark => Some('\u{200f}'),
            Self::LeftEmbedding => Some('\u{202a}'),
            Self::RightEmbedding => Some('\u{202b}'),
            Self::PopFormatting => Some('\u{202c}'),
            Self::LeftOverride => Some('\u{202d}'),
            Self::LeftIsolate => Some('\u{2066}'),
            Self::RightIsolate => Some('\u{2067}'),
            Self::FirstStrongIsolate => Some('\u{2068}'),
            Self::PopIsolate => Some('\u{2069}'),
            Self::UnitSeparator => Some('\u{001f}'),
            Self::Delete => Some('\u{007f}'),
            Self::LastC1 => Some('\u{009f}'),
            _ => None,
        }
    }
}

mod time;
pub use time::{TimeField, TimeForm};
