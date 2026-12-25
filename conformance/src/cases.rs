use clap::ValueEnum;
macro_rules! steps {
    ($($(#[$attr:meta])* $step:ident, $expected:literal);+ $(;)?) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum, serde::Serialize, serde::Deserialize)]
        pub enum Step { $($(#[$attr])* $step),+ }

        impl Step {
            pub fn expected(self) -> &'static str {
                match self { $(Self::$step => $expected),+ }
            }
        }
    };
}

steps! {
    Initial, "none with null answer fields";
    Connect, "started with the exact destination, browser cookie and configured terms";
    Declined, "not-shared and no permission or further traffic";
    Connected, "connected with version 1 and exactly one first read";
    OtherBrowser, "ignored without the session cookie, connected with it";
    WrongHandle, "ignored with the wrong handle and no read";
    WrongAgent, "ignored unless iss is the origin of the personal agent, once";
    ReturnTwice, "ignored after the first return, with no second read";
    MalformedReturn, "malformed returns ignored, extra members ignored";
    SwappedPermission, "refused when the permission belongs to another request";
    Reconnect, "a new handle replaces the first attempt";
    ReconnectFailed, "an unsuccessful connect drops the old attempt";
    AlreadyConnected, "an active permission avoids network traffic";
    ConnectAfterOver, "revoked until the new permission succeeds, then received starts again";
    RestartAttempt, "restart drops the open attempt";
    RepeatRead, "unchanged with the current deadline";
    NewVersion, "updated with version 2";
    Unreachable, "unreachable with the same answer and deadline";
    SetAside, "cleared with the stored text removed";
    Reshare, "updated with version 3";
    Revocation, "revoked with the stored text removed";
    StopsReading, "revoked again with no additional read";
    RestartRevoked, "revoked after restart";
    UseBy, "active before the deadline, expired with text removed at it, active again after sync";
    OfflineUseBy, "active before the deadline, expired with text removed at it, unreachable while offline";
    ShareOnce, "useBy moves forward up to askBy, then the permission expires";
    Received, "reads report the highest retained version, including after text deletion";
    ReceivedAfterRestart, "the highest retained version survives restart after text deletion";
    NewToken, "one new token and read after 401, no third attempt";
    NoRedirect, "unreachable on both redirects, with no request to the second listener";
    LowerVersion, "unreachable with version 2 and its deadline intact";
    ChangedText, "unreachable with the held text and deadline intact";
    UnusableReplies, "404, 500, non-JSON and malformed JSON leave the held answer intact";
    SlowReply, "unreachable within three seconds of sending a read";
    SlowToken, "unreachable within three seconds of requesting a token";
    UnknownMembers, "unchanged while ignoring extra members and media type";
    RevokedTraffic, "revoked reply stops all requests, including token requests";
    TerminalExpiry, "expired reply removes the held text and stops all traffic across restart";
    RestartActive, "same active answer and deadline after restart";
    RestartCleared, "cleared with null answer fields after restart";
    RevokedWithAnswer, "revoked deletes the held answer even when the reply includes one";
    MissingMember, "missing required members leave the held answer intact";
    EmptyText, "empty text leaves the held answer intact";
    LineRule, "forbidden line characters and white space leave the held answer intact";
    BeforeAsked, "no requests before a user call or between idle calls";
    AskUnusable, "unusable permission requests open no attempt";
    AskNewToken, "one new token and retry on 401 for asks and first reads";
    AskNoRedirect, "the permission request never follows a redirect";
    FirstReadWaits, "same first read after a pause of at least one second";
    FirstReadBroken, "malformed first reply retains nothing and stays open";
    FirstReadRefused, "404 drops the id and stops first reads";
    AttemptDeadline, "past and elapsed deadlines end attempts and discard late replies";
    OneReadAtATime, "two concurrent syncs serialize their reads while the view stays available";
    #[value(name = "read-404")]
    Read404, "later 404 preserves the answer until useBy and allows another sync";
    FirstReadTerminal, "a terminal first read completes the attempt and stops traffic";
    FirstReadEmpty, "first read can clear, and the next read reports received=0";
    ExpiredOnArrival, "past useBy keeps a version without storing its text";
    LowerAfterDeletion, "a lower version can be used after deletion while received stays high";
    ExpiredWithAnswer, "expired settles the read even with an answer and missing members";
    TokenRefused, "token refusal starts nothing and sends no permission request";
    WaitingOver, "a waiting first read takes priority over a revoked permission";
    ConnectedWithoutAnswer, "a permission that stands still connects without a held answer";
    RefusedOrigin, "an insecure non-loopback origin is refused without sending anything";
    SameOriginRedirect, "the company does not follow same-origin redirects";
    SlowBody, "the limit covers the last byte of a read";
    PermissiveLine, "valid text and different question and purpose are kept";
    IdentifierSize, "the identifier boundary is 128 and extra 201 members are ignored";
    Deadline401, "a late 401 cannot trigger another token request or read";
    UseByForms, "useBy accepts precise UTC time forms and rejects malformed times";
    AskByForms, "askBy accepts precise UTC time forms and rejects malformed times";
    DecideByForms, "decideBy accepts precise UTC time forms and rejects malformed times";
    RestartExpired, "expired with null answer fields after time passes while stopped";
}
