use openangel_conformance::*;

pub fn expected(field: TimeField, form: TimeForm) -> (Fault, Finding) {
    let (whole, millis) = match field {
        TimeField::UseBy => (
            Fault::RequireUseByWholeSeconds,
            Fault::RequireUseByMilliseconds,
        ),
        TimeField::AskBy => (
            Fault::RequireAskByWholeSeconds,
            Fault::RequireAskByMilliseconds,
        ),
        TimeField::DecideBy => (
            Fault::RequireDecideByWholeSeconds,
            Fault::RequireDecideByMilliseconds,
        ),
    };
    if form.valid() {
        let fault = if form == TimeForm::ThreeDigits {
            whole
        } else {
            millis
        };
        let finding = if field == TimeField::DecideBy {
            Finding::outcome(
                CompanyRoute::Connect,
                Outcome::Started,
                Outcome::Unreachable,
            )
        } else {
            Finding::sync(Outcome::Updated, Outcome::Unreachable)
        };
        (fault, finding)
    } else if field == TimeField::DecideBy {
        (
            Fault::OpenAttemptOnUnusableAsk,
            Finding::attempt(AttemptState::None, AttemptState::Open),
        )
    } else {
        (
            Fault::TrustUnusableRead,
            Finding::sync(Outcome::Unreachable, Outcome::Unchanged),
        )
    }
}
