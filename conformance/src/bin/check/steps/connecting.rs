use crate::error::{FixtureError, Result};
use openangel_conformance::{
    ACCOUNT, AttemptState, CompanyRoute, Finding, HeldState, MalformedReturnCase, OtherBrowserCase,
    Outcome, ReadQuery,
};
use reqwest::Url;

use crate::{
    fixture::{Browser, V1, check_outcome},
    observe::Mark,
    personal::real::Real,
};

async fn decided(f: &mut Real) -> Result<(String, Url)> {
    let handle = f.company.browser.connect().await?;
    let url = f.decide(&handle, true).await?;
    f.remember_permission(&url)?;
    Ok((handle, url))
}

pub async fn connect(mut f: Real) -> Result<()> {
    let handle = f.company.browser.connect().await?;
    let request = f.request(&handle).await?;
    if request["account"] != ACCOUNT
        || request["lastsSeconds"] != f.terms.lasts
        || request["stopWithinSeconds"] != f.terms.stop
    {
        return Err(Finding::RequestTerms.into());
    }
    f.company.attempt(AttemptState::Open).await?;
    f.company.empty(HeldState::None).await
}

pub async fn declined(mut f: Real) -> Result<()> {
    let handle = f.company.browser.connect().await?;
    let url = f.decide(&handle, false).await?;
    if !url.query_pairs().eq([("request".into(), handle.into())]) {
        return Err(FixtureError::new("owner decline did not return the request alone").into());
    }
    let count = f.relay.log.mark();
    f.company
        .browser
        .returned(url, true, Outcome::NotShared)
        .await?;
    disconnected(&f, count).await
}

pub async fn reconnect(mut f: Real) -> Result<()> {
    let handle = f.company.browser.connect().await?;
    let first = f.decide(&handle, true).await?;
    let next = f.company.browser.connect().await?;
    if next == handle {
        return Err(Finding::ReusedHandle.into());
    }
    ignored(&f, first, true).await?;
    f.company.attempt(AttemptState::Open).await?;
    let url = f.decide(&next, true).await?;
    f.company
        .browser
        .returned(url, true, Outcome::Connected)
        .await
}

pub async fn connected(mut f: Real) -> Result<()> {
    let (handle, url) = decided(&mut f).await?;
    f.company
        .browser
        .returned(url, true, Outcome::Connected)
        .await?;
    f.company.attempt(AttemptState::None).await?;
    f.company.active(V1).await?;
    first_read(&f, &handle)
}

pub async fn other_browser(f: Real, case: OtherBrowserCase) -> Result<()> {
    let cookie: fn(&Browser) -> Result<Option<String>> = match case {
        OtherBrowserCase::SecondBrowserReplacesAttempt => return second_browser(f).await,
        OtherBrowserCase::NoCookie => |_| Ok(None),
        OtherBrowserCase::ForeignCookie => |browser| Ok(Some(browser.foreign_cookie())),
        OtherBrowserCase::ForgedCookie => {
            |browser| Ok(Some(browser.forged_cookie().ok_or(Finding::Cookie)?))
        }
    };
    wrong_browser_cookie(f, cookie).await
}

async fn wrong_browser_cookie(
    mut f: Real,
    cookie: fn(&Browser) -> Result<Option<String>>,
) -> Result<()> {
    let (_, url) = decided(&mut f).await?;
    let cookie = cookie(&f.company.browser)?;
    let count = f.relay.log.mark();
    let response = f
        .company
        .browser
        .return_with_cookie(url.clone(), cookie.as_deref())
        .await?;
    check_outcome(&response, CompanyRoute::Return, Outcome::Ignored)?;
    f.company.attempt(AttemptState::Open).await?;
    f.relay.log.quiet_since(count)?;
    f.company
        .browser
        .returned(url, true, Outcome::Connected)
        .await
}

async fn second_browser(mut f: Real) -> Result<()> {
    let (first, original_return) = decided(&mut f).await?;
    let mut browser = f.company.browser.fresh();
    let next = browser.connect().await?;
    if first == next {
        return Err(Finding::ReusedHandle.into());
    }
    f.company.attempt(AttemptState::Open).await?;
    ignored(&f, original_return, true).await?;
    f.company.attempt(AttemptState::Open).await?;
    let url = f.decide(&next, true).await?;
    f.remember_permission(&url)?;
    browser.returned(url, true, Outcome::Connected).await?;
    f.company.attempt(AttemptState::None).await?;
    f.company.active(V1).await?;
    first_read(&f, &next)
}

pub async fn wrong_handle(mut f: Real) -> Result<()> {
    let (_, url) = decided(&mut f).await?;
    let wrong = with_query(
        &url,
        &format!("request=another&permission={}", f.permission()?),
    );
    ignored(&f, wrong, true).await?;
    f.company.attempt(AttemptState::Open).await?;
    f.company
        .browser
        .returned(url, true, Outcome::Connected)
        .await
}

pub async fn return_twice(mut f: Real) -> Result<()> {
    let (_, url) = decided(&mut f).await?;
    f.company
        .browser
        .returned(url.clone(), true, Outcome::Connected)
        .await?;
    ignored(&f, url, true).await
}

pub async fn restart_attempt(mut f: Real) -> Result<()> {
    let (_, url) = decided(&mut f).await?;
    f.company.restart().await?;
    f.company.attempt(AttemptState::None).await?;
    ignored(&f, url, true).await?;
    let count = f.relay.log.mark();
    disconnected(&f, count).await
}

pub async fn initial(f: Real) -> Result<()> {
    f.company.attempt(AttemptState::None).await?;
    f.company.empty(HeldState::None).await?;
    f.relay.log.quiet_since(Mark::START)
}

fn first_read(f: &Real, handle: &str) -> Result<()> {
    f.relay.log.reads_since(
        Mark::START,
        f.permission()?,
        &[ReadQuery::Request(handle.into())],
    )
}

async fn disconnected(f: &Real, count: Mark) -> Result<()> {
    f.company.attempt(AttemptState::None).await?;
    f.company.empty(HeldState::None).await?;
    f.company.sync(Outcome::NotConnected).await?;
    f.relay.log.quiet_since(count)
}

async fn ignored(f: &Real, url: Url, same: bool) -> Result<()> {
    let count = f.relay.log.mark();
    f.company
        .browser
        .returned(url, same, Outcome::Ignored)
        .await?;
    f.relay.log.quiet_since(count)
}

fn with_query(url: &Url, query: &str) -> Url {
    let mut url = url.clone();
    url.set_query(Some(query));
    url
}

pub async fn malformed(mut f: Real, case: MalformedReturnCase) -> Result<()> {
    let (handle, url) = decided(&mut f).await?;
    let good = url
        .query()
        .ok_or_else(|| FixtureError::new("owner return missing query"))?;
    let query = match case {
        MalformedReturnCase::DuplicateRequest => format!("{good}&request={handle}"),
        MalformedReturnCase::DuplicatePermission => {
            format!("{good}&permission={}", f.permission()?)
        }
        MalformedReturnCase::EmptyPermission => format!("request={handle}&permission"),
        MalformedReturnCase::BadPermission => format!("request={handle}&permission=bad%2Fid"),
        MalformedReturnCase::BadReturnRequest => {
            format!("request=bad%2Fid&permission={}", f.permission()?)
        }
        MalformedReturnCase::MissingReturnRequest => format!("permission={}", f.permission()?),
        MalformedReturnCase::ExtraReturnMembers => {
            let url = with_query(
                &url,
                &format!("{good}&paragraph=forged&status=revoked&decision=no"),
            );
            f.company
                .browser
                .returned(url, true, Outcome::Connected)
                .await?;
            f.company.active(V1).await?;
            return Ok(());
        }
    };
    ignored(&f, with_query(&url, &query), true).await?;
    f.company.attempt(AttemptState::Open).await?;
    Ok(())
}

pub async fn swapped(mut f: Real) -> Result<()> {
    let first = f.company.browser.connect().await?;
    let original = f.decide(&first, true).await?;
    let next = f.company.browser.connect().await?;
    let swapped = with_query(
        &original,
        &format!(
            "request={next}&permission={}",
            Real::permission_from(&original)?
        ),
    );
    f.company
        .browser
        .returned(swapped, true, Outcome::Refused)
        .await?;
    let count = f.relay.log.mark();
    disconnected(&f, count).await
}

pub async fn already_connected(mut f: Real) -> Result<()> {
    f.share().await?;
    let count = f.relay.log.mark();
    check_outcome(
        &f.company.browser.connect_response().await?,
        CompanyRoute::Connect,
        Outcome::Connected,
    )?;
    f.relay.log.quiet_since(count)?;
    f.company.active(V1).await?;
    Ok(())
}

pub async fn after_over(mut f: Real) -> Result<()> {
    let (_, url) = decided(&mut f).await?;
    f.company
        .browser
        .returned(url, true, Outcome::Connected)
        .await?;
    f.change_answer(Some(crate::fixture::SECOND)).await?;
    f.company.sync(Outcome::Updated).await?;
    f.revoke().await?;
    f.company.sync(Outcome::Revoked).await?;
    let handle = f.company.browser.connect().await?;
    f.company.attempt(AttemptState::Open).await?;
    f.company.empty(HeldState::Revoked).await?;
    let count = f.relay.log.mark();
    f.company.sync(Outcome::Revoked).await?;
    f.relay.log.quiet_since(count)?;
    let next = f.relay.log.mark();
    let url = f.decide(&handle, true).await?;
    f.remember_permission(&url)?;
    f.company
        .browser
        .returned(url, true, Outcome::Connected)
        .await?;
    f.company.active(V1).await?;
    f.company.sync(Outcome::Unchanged).await?;
    f.relay.log.reads_since(
        next,
        f.permission()?,
        &[ReadQuery::Request(handle), ReadQuery::Received(1)],
    )
}
