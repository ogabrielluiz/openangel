use openangel_conformance::*;

#[allow(unreachable_patterns)]
pub fn expected(case: Case) -> Option<(Fault, Finding)> {
    use Fault::*;
    Some(match case {
        Case::FirstReadTerminal(_) => (
            RejectFirstTerminal,
            Finding::outcome(CompanyRoute::Return, Outcome::Connected, Outcome::Waiting),
        ),
        Case::Single(SingleCase::ReconnectFailed) => (
            KeepAttemptOnAskFailure,
            Finding::attempt(AttemptState::None, AttemptState::Open),
        ),
        Case::OtherBrowser(OtherBrowserCase::SecondBrowserReplacesAttempt) => (
            KeepAttemptsPerBrowser,
            Finding::outcome(CompanyRoute::Return, Outcome::Ignored, Outcome::Connected),
        ),
        Case::Time(field, form) => super::time::expected(field, form),
        Case::Single(SingleCase::Initial) => (
            StartCleared,
            Finding::state(HeldState::None, HeldState::Cleared),
        ),
        Case::Single(SingleCase::Connected) => (
            DropFirst,
            Finding::state(HeldState::Active, HeldState::None),
        ),
        Case::Single(SingleCase::Connect) => (WrongAccount, Finding::RequestTerms),
        Case::Single(SingleCase::Declined) => (
            KeepDeclined,
            Finding::attempt(AttemptState::None, AttemptState::Open),
        ),
        Case::OtherBrowser(OtherBrowserCase::NoCookie)
        | Case::OtherBrowser(OtherBrowserCase::ForeignCookie)
        | Case::OtherBrowser(OtherBrowserCase::ForgedCookie) => (
            AcceptOtherBrowser,
            Finding::outcome(CompanyRoute::Return, Outcome::Ignored, Outcome::Connected),
        ),
        Case::Single(SingleCase::WrongHandle)
        | Case::IdentifierSize(IdentifierSizeCase::ReturnHandle129)
        | Case::MalformedReturn(MalformedReturnCase::BadReturnRequest)
        | Case::MalformedReturn(MalformedReturnCase::MissingReturnRequest) => (
            IgnoreReturnHandle,
            Finding::outcome(CompanyRoute::Return, Outcome::Ignored, Outcome::Connected),
        ),
        Case::WrongAgent(case) => (
            match case {
                WrongAgentCase::MissingIss => AllowMissingIss,
                WrongAgentCase::OtherIss => IgnoreIss,
                WrongAgentCase::IssWithSlash => CompareIssAsUrl,
                WrongAgentCase::DuplicateIss => AllowDuplicateReturnMembers,
            },
            Finding::outcome(CompanyRoute::Return, Outcome::Ignored, Outcome::Connected),
        ),
        Case::Single(SingleCase::ReturnTwice) => (
            AcknowledgeReplay,
            Finding::outcome(CompanyRoute::Return, Outcome::Ignored, Outcome::Connected),
        ),
        Case::MalformedReturn(MalformedReturnCase::DuplicateRequest)
        | Case::MalformedReturn(MalformedReturnCase::DuplicatePermission) => (
            AllowDuplicateReturnMembers,
            Finding::outcome(CompanyRoute::Return, Outcome::Ignored, Outcome::Connected),
        ),
        Case::Single(SingleCase::SwappedPermission) => (
            WaitOnMissing,
            Finding::outcome(CompanyRoute::Return, Outcome::Refused, Outcome::Waiting),
        ),
        Case::Single(SingleCase::Reconnect) => (ReuseAttempt, Finding::ReusedHandle),
        Case::AlreadyConnected(AlreadyConnectedCase::ConnectActive) => (
            AskWhenConnected,
            Finding::TrafficCount {
                expected: 3,
                actual: 4,
            },
        ),
        Case::Single(SingleCase::ConnectAfterOver) => (
            BlockAfterRevoked,
            Finding::outcome(CompanyRoute::Connect, Outcome::Started, Outcome::Connected),
        ),
        Case::Single(SingleCase::RestartAttempt) => (
            KeepAttemptOnRestart,
            Finding::attempt(AttemptState::None, AttemptState::Open),
        ),
        Case::Single(SingleCase::RepeatRead) => (KeepDeadline, Finding::Deadline),
        Case::Single(SingleCase::Unreachable) => (
            DropOffline,
            Finding::state(HeldState::Active, HeldState::None),
        ),
        Case::Single(SingleCase::NewVersion) => (
            KeepOldVersion,
            Finding::Version {
                expected: 2,
                actual: 1,
            },
        ),
        Case::Single(SingleCase::SetAside) => (
            KeepOnEmpty,
            Finding::FileHolds(openangel_conformance::SECOND.into()),
        ),
        Case::Single(SingleCase::Reshare) => (
            IgnoreReshare,
            Finding::state(HeldState::Active, HeldState::Cleared),
        ),
        Case::Single(SingleCase::Revocation) => (
            KeepOnRevoke,
            Finding::FileHolds(openangel_conformance::THIRD.into()),
        ),
        Case::Single(SingleCase::StopsReading) => (
            ReadAfterRevocation,
            Finding::ReadCount {
                before: 2,
                after: 3,
            },
        ),
        Case::Single(SingleCase::RestartRevoked) => (
            ForgetRevocation,
            Finding::state(HeldState::Revoked, HeldState::None),
        ),
        Case::Single(SingleCase::UseBy)
        | Case::Single(SingleCase::OfflineUseBy)
        | Case::Single(SingleCase::RestartExpired) => (
            IgnoreClock,
            Finding::FileHolds(openangel_conformance::FIRST.into()),
        ),
        Case::Single(SingleCase::Received) => (ClearReceived, Finding::ReadProof),
        Case::Single(SingleCase::ReceivedAfterRestart) => (ForgetReceived, Finding::ReadProof),
        Case::Single(SingleCase::ShareOnce) => (ChangeShareDeadline, Finding::ShareDeadline),
        Case::NewToken(NewTokenCase::Read401Recovers) => (
            SkipReadRetry,
            Finding::RetrySequence(vec![
                Call::Token,
                Call::Ask(Some(1)),
                Call::Read {
                    token: Some(1),
                    permission: openangel_conformance::SCRIPT_PERMISSION.into(),
                    query: ReadQuery::Request(openangel_conformance::SCRIPT_REQUEST.into()),
                },
                Call::Read {
                    token: Some(1),
                    permission: openangel_conformance::SCRIPT_PERMISSION.into(),
                    query: ReadQuery::Received(1),
                },
            ]),
        ),
        Case::NewToken(NewTokenCase::Read401Twice) => (
            RetryReadTwice,
            Finding::RetrySequence(vec![
                Call::Token,
                Call::Ask(Some(1)),
                Call::Read {
                    token: Some(1),
                    permission: openangel_conformance::SCRIPT_PERMISSION.into(),
                    query: ReadQuery::Request(openangel_conformance::SCRIPT_REQUEST.into()),
                },
                Call::Read {
                    token: Some(1),
                    permission: openangel_conformance::SCRIPT_PERMISSION.into(),
                    query: ReadQuery::Received(1),
                },
                Call::Token,
                Call::Read {
                    token: Some(2),
                    permission: openangel_conformance::SCRIPT_PERMISSION.into(),
                    query: ReadQuery::Received(1),
                },
                Call::Token,
                Call::Read {
                    token: Some(3),
                    permission: openangel_conformance::SCRIPT_PERMISSION.into(),
                    query: ReadQuery::Received(1),
                },
            ]),
        ),
        Case::NoRedirect(NoRedirectCase::CrossTokenRedirect)
        | Case::SameOriginRedirect(SameOriginRedirectCase::SameTokenRedirect) => {
            (FollowTokenRedirect, Finding::Redirect(Route::Token))
        }
        Case::NoRedirect(NoRedirectCase::CrossReadRedirect)
        | Case::SameOriginRedirect(SameOriginRedirectCase::SameReadRedirect) => {
            (FollowReadRedirect, Finding::Redirect(Route::Read))
        }
        Case::Single(SingleCase::LowerVersion) => (
            AcceptLowerVersion,
            Finding::sync(Outcome::Unreachable, Outcome::Updated),
        ),
        Case::Single(SingleCase::ChangedText) => (
            AcceptChangedText,
            Finding::sync(Outcome::Unreachable, Outcome::Unchanged),
        ),
        Case::Reply(ReplyCase::MissingPermission)
        | Case::Reply(ReplyCase::ServerError)
        | Case::Reply(ReplyCase::InvalidJson)
        | Case::Reply(ReplyCase::MissingAnswer)
        | Case::Reply(ReplyCase::ArrayBody)
        | Case::Reply(ReplyCase::WrongStatus)
        | Case::Reply(ReplyCase::AnswerString)
        | Case::Reply(ReplyCase::ZeroVersion)
        | Case::Reply(ReplyCase::NegativeVersion)
        | Case::Reply(ReplyCase::FractionVersion)
        | Case::Reply(ReplyCase::StringVersion)
        | Case::Reply(ReplyCase::Tomorrow)
        | Case::Reply(ReplyCase::OffsetTime)
        | Case::Reply(ReplyCase::BooleanText)
        | Case::Reply(ReplyCase::MissingAskBy)
        | Case::Reply(ReplyCase::MissingStatus)
        | Case::Reply(ReplyCase::MissingText)
        | Case::Reply(ReplyCase::MissingVersion)
        | Case::Reply(ReplyCase::MissingUseBy) => (
            TrustUnusableRead,
            Finding::sync(Outcome::Unreachable, Outcome::Unchanged),
        ),
        Case::Reply(ReplyCase::UseAfterAsk) => (
            IgnoreAskByCap,
            Finding::sync(Outcome::Unreachable, Outcome::Updated),
        ),
        Case::Reply(ReplyCase::LongText | ReplyCase::LongCombiningText) => (
            IgnoreLineLength,
            Finding::sync(Outcome::Unreachable, Outcome::Updated),
        ),
        Case::Reply(ReplyCase::MissingPurpose) | Case::Reply(ReplyCase::MissingQuestion) => (
            IgnoreReplyDescription,
            Finding::sync(Outcome::Unreachable, Outcome::Updated),
        ),
        Case::Reply(ReplyCase::CarriageReturn)
        | Case::Reply(ReplyCase::VerticalTab)
        | Case::Reply(ReplyCase::FormFeed)
        | Case::Reply(ReplyCase::NextLine)
        | Case::Reply(ReplyCase::LineSeparator)
        | Case::Reply(ReplyCase::ParagraphSeparator)
        | Case::Reply(ReplyCase::Tab)
        | Case::Reply(ReplyCase::Nul)
        | Case::Reply(ReplyCase::RightOverride)
        | Case::Reply(ReplyCase::LineFeed)
        | Case::Reply(ReplyCase::ArabicLetterMark)
        | Case::Reply(ReplyCase::LeftMark)
        | Case::Reply(ReplyCase::RightMark)
        | Case::Reply(ReplyCase::LeftEmbedding)
        | Case::Reply(ReplyCase::RightEmbedding)
        | Case::Reply(ReplyCase::PopFormatting)
        | Case::Reply(ReplyCase::LeftOverride)
        | Case::Reply(ReplyCase::LeftIsolate)
        | Case::Reply(ReplyCase::RightIsolate)
        | Case::Reply(ReplyCase::FirstStrongIsolate)
        | Case::Reply(ReplyCase::PopIsolate)
        | Case::Reply(ReplyCase::UnitSeparator)
        | Case::Reply(ReplyCase::Delete)
        | Case::Reply(ReplyCase::LastC1) => (
            AcceptForbiddenLineCharacters,
            Finding::sync(Outcome::Unreachable, Outcome::Updated),
        ),
        Case::Reply(ReplyCase::Spaces)
        | Case::Reply(ReplyCase::EmptyText)
        | Case::Reply(ReplyCase::NonbreakingSpace | ReplyCase::IdeographicSpace) => (
            AcceptBlankLine,
            Finding::sync(Outcome::Unreachable, Outcome::Updated),
        ),
        Case::Single(SingleCase::SlowReply) | Case::SlowBody(SlowBodyCase::DrippedRead) => {
            (LongReadTimeout, Finding::Timeout(Route::Read))
        }
        Case::SlowToken(SlowTokenCase::SlowToken) => {
            (LongTokenTimeout, Finding::Timeout(Route::Token))
        }
        Case::UnknownMembers(UnknownMembersCase::ReplyExtraMembers) => (
            RejectUnknown,
            Finding::sync(Outcome::Unchanged, Outcome::Unreachable),
        ),
        Case::Single(SingleCase::RevokedTraffic) => (
            TokenAfterRevocation,
            Finding::TrafficCount {
                expected: 4,
                actual: 5,
            },
        ),
        Case::Single(SingleCase::TerminalExpiry) => (
            ReadAfterExpiry,
            Finding::TrafficCount {
                expected: 4,
                actual: 6,
            },
        ),
        Case::Single(SingleCase::RestartActive) => (
            ForgetActive,
            Finding::state(HeldState::Active, HeldState::None),
        ),
        Case::Single(SingleCase::RestartCleared) => (
            ForgetCleared,
            Finding::state(HeldState::Cleared, HeldState::None),
        ),
        Case::Single(SingleCase::RevokedWithAnswer) => (
            RejectRevokedAnswer,
            Finding::sync(Outcome::Revoked, Outcome::Unreachable),
        ),
        Case::BeforeAsked(BeforeAskedCase::StartupSilence) => (
            StartupToken,
            Finding::TrafficCount {
                expected: 0,
                actual: 1,
            },
        ),
        Case::AskUnusable(AskUnusableCase::AskBadHandle)
        | Case::IdentifierSize(IdentifierSizeCase::AskHandle129) => (
            IgnoreAskIdentifier,
            Finding::outcome(
                CompanyRoute::Connect,
                Outcome::Unreachable,
                Outcome::Started,
            ),
        ),
        Case::AskNewToken(AskNewTokenCase::Ask401Recovers) => (
            SkipAskRetry,
            Finding::RetrySequence(vec![Call::Token, Call::Ask(Some(1))]),
        ),
        Case::Single(SingleCase::AskNoRedirect)
        | Case::SameOriginRedirect(SameOriginRedirectCase::SameAskRedirect) => {
            (FollowAskRedirect, Finding::Redirect(Route::Ask))
        }
        Case::FirstReadWaits(FirstReadWaitsCase::ImmediateFirstFailure) => {
            (RetryWithoutPause, Finding::RetryPause)
        }
        Case::Single(SingleCase::FirstReadBroken) => (
            IgnoreReplyDescription,
            Finding::outcome(CompanyRoute::Return, Outcome::Waiting, Outcome::Connected),
        ),
        Case::FirstReadRefused(FirstReadRefusedCase::First404Immediate)
        | Case::FirstReadRefused(FirstReadRefusedCase::First404AfterWait) => (
            KeepRefusedAttempt,
            Finding::attempt(AttemptState::None, AttemptState::Open),
        ),
        Case::AttemptDeadline(AttemptDeadlineCase::PastDecision)
        | Case::AttemptDeadline(AttemptDeadlineCase::BrowserDeadline)
        | Case::AttemptDeadline(AttemptDeadlineCase::WaitingDeadline) => (
            IgnoreDecideBy,
            Finding::attempt(AttemptState::None, AttemptState::Open),
        ),
        Case::Single(SingleCase::OneReadAtATime) => (OverlapReads, Finding::ReadOverlap),
        Case::Single(SingleCase::Read404) => (
            DropAnswerOn404,
            Finding::state(HeldState::Active, HeldState::Cleared),
        ),
        Case::Single(SingleCase::FirstReadEmpty) => (
            RejectFirstEmpty,
            Finding::outcome(CompanyRoute::Return, Outcome::Connected, Outcome::Waiting),
        ),
        Case::Single(SingleCase::ExpiredOnArrival) => (
            IgnoreClock,
            Finding::state(HeldState::Expired, HeldState::Active),
        ),
        Case::Single(SingleCase::LowerAfterDeletion) => (
            CompareDeletedVersion,
            Finding::sync(Outcome::Updated, Outcome::Unreachable),
        ),
        Case::Single(SingleCase::ExpiredWithAnswer) => (
            KeepOnExpiry,
            Finding::FileHolds(openangel_conformance::FIRST.into()),
        ),
        Case::Single(SingleCase::TokenRefused) => (
            RetryRefusedToken,
            Finding::CallSequence(vec![Call::Token, Call::Token]),
        ),
        Case::WaitingOver(WaitingOverCase::WaitingAfterRevoked) => (
            PreferOverWhileWaiting,
            Finding::sync(Outcome::Updated, Outcome::Revoked),
        ),
        Case::FirstReadWaits(FirstReadWaitsCase::SlowFirstFailure) => {
            (PauseFromStart, Finding::RetryPause)
        }
        Case::ConnectedWithoutAnswer(ConnectedWithoutAnswerCase::ConnectCleared)
        | Case::ConnectedWithoutAnswer(ConnectedWithoutAnswerCase::ConnectClockExpired) => (
            StartWithoutHeldText,
            Finding::outcome(CompanyRoute::Connect, Outcome::Connected, Outcome::Started),
        ),
        Case::RefusedOrigin(RefusedOriginCase::LocalhostOrigin)
        | Case::RefusedOrigin(RefusedOriginCase::UnspecifiedOrigin) => (
            AllowInsecureOrigin,
            Finding::outcome(
                CompanyRoute::Connect,
                Outcome::Unreachable,
                Outcome::Started,
            ),
        ),
        Case::SlowToken(SlowTokenCase::AskAfterTokenTimeout) => (
            AskWithoutToken,
            Finding::UnexpectedRequest(openangel_conformance::RequestIssue::AskBearer),
        ),
        Case::PermissiveLine(
            PermissiveLineCase::AstralLimit | PermissiveLineCase::CombiningLimit,
        ) => (
            CountTextBytes,
            Finding::sync(Outcome::Updated, Outcome::Unreachable),
        ),
        Case::PermissiveLine(PermissiveLineCase::ZeroWidthSpace) => (
            RejectZeroWidthSpace,
            Finding::sync(Outcome::Updated, Outcome::Unreachable),
        ),
        Case::PermissiveLine(PermissiveLineCase::OtherQuestionAndPurpose) => (
            RequireEchoedDescription,
            Finding::sync(Outcome::Updated, Outcome::Unreachable),
        ),
        Case::IdentifierSize(IdentifierSizeCase::AskHandle128)
        | Case::IdentifierSize(IdentifierSizeCase::ReturnIds128) => (
            RestrictIdentifierLength,
            Finding::outcome(
                CompanyRoute::Connect,
                Outcome::Started,
                Outcome::Unreachable,
            ),
        ),
        Case::IdentifierSize(IdentifierSizeCase::AskExtraId128)
        | Case::IdentifierSize(IdentifierSizeCase::AskExtraId129) => (
            RejectAskExtraMembers,
            Finding::outcome(
                CompanyRoute::Connect,
                Outcome::Started,
                Outcome::Unreachable,
            ),
        ),
        Case::IdentifierSize(IdentifierSizeCase::ReturnPermission129)
        | Case::MalformedReturn(MalformedReturnCase::EmptyPermission)
        | Case::MalformedReturn(MalformedReturnCase::BadPermission) => (
            IgnorePermissionIdentifier,
            Finding::outcome(CompanyRoute::Return, Outcome::Ignored, Outcome::Refused),
        ),
        Case::Deadline401(Deadline401Case::LateUnauthorized) => {
            (IgnoreDecideByInFlight, Finding::TrafficAfterDecision)
        }
        Case::MalformedReturn(MalformedReturnCase::ExtraReturnMembers) => (
            RejectReturnExtraMembers,
            Finding::outcome(CompanyRoute::Return, Outcome::Connected, Outcome::Ignored),
        ),
        Case::AskUnusable(AskUnusableCase::Ask400)
        | Case::AskUnusable(AskUnusableCase::Ask429)
        | Case::AskUnusable(AskUnusableCase::Ask500)
        | Case::AskUnusable(AskUnusableCase::AskBadTime)
        | Case::AskUnusable(AskUnusableCase::AskNotJson)
        | Case::AskUnusable(AskUnusableCase::AskMissingHandle)
        | Case::AskUnusable(AskUnusableCase::AskMissingDeadline) => (
            OpenAttemptOnUnusableAsk,
            Finding::attempt(AttemptState::None, AttemptState::Open),
        ),
        Case::AskUnusable(AskUnusableCase::AskSlow) => {
            (LongAskTimeout, Finding::Timeout(Route::Ask))
        }
        Case::AskNewToken(AskNewTokenCase::Ask401Twice) => (
            ThirdAskRetry,
            Finding::RetrySequence(vec![
                Call::Token,
                Call::Ask(Some(1)),
                Call::Token,
                Call::Ask(Some(2)),
                Call::Token,
                Call::Ask(Some(3)),
            ]),
        ),
        Case::AskNewToken(AskNewTokenCase::First401Recovers) => (
            SkipReadRetry,
            Finding::RetrySequence(vec![Call::Token, Call::Ask(Some(1)), first_read_call(1)]),
        ),
        Case::AskNewToken(AskNewTokenCase::First401Twice) => (
            RetryReadTwice,
            Finding::RetrySequence(vec![
                Call::Token,
                Call::Ask(Some(1)),
                first_read_call(1),
                Call::Token,
                first_read_call(2),
                Call::Token,
                first_read_call(3),
            ]),
        ),
        Case::AttemptDeadline(AttemptDeadlineCase::LateReturnReply) => (
            IgnoreDecideByInFlight,
            Finding::outcome(CompanyRoute::Return, Outcome::Ignored, Outcome::Connected),
        ),
        Case::AttemptDeadline(AttemptDeadlineCase::LateSyncReply) => (
            IgnoreDecideByInFlight,
            Finding::sync(Outcome::Unreachable, Outcome::Updated),
        ),
        Case::UnknownMembers(UnknownMembersCase::OtherMediaType) => (
            RejectOtherMedia,
            Finding::sync(Outcome::Unchanged, Outcome::Unreachable),
        ),
        Case::BeforeAsked(BeforeAskedCase::IdleSilence) => (
            AskWhenIdle,
            Finding::TrafficCount {
                expected: 3,
                actual: 4,
            },
        ),
        _ => return None,
    })
}

fn first_read_call(token: usize) -> Call {
    Call::Read {
        token: Some(token),
        permission: SCRIPT_PERMISSION.into(),
        query: ReadQuery::Request(SCRIPT_REQUEST.into()),
    }
}
