mod markup;
pub(crate) use markup::Markup;

fn page(title: &str, body: &Markup, csrf: Option<&str>) -> Markup {
    let sign_out = csrf.map_or_else(Markup::default, |value| {
        markup::markup!(r#"<form method="post" action="/sign-out"><input type="hidden" name="csrf" value="{value}"><button>Sign out</button></form>"#, value)
    });
    markup::markup!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<link rel="stylesheet" href="/screen.css">
</head>
<body>
<header class="bar"><a href="/">OpenAngel</a>{sign_out}</header>
<main>
{body}
</main>
</body>
</html>
"#,
        title,
        sign_out,
        body,
    )
}

pub(crate) fn sign_in(next: &str, wrong: bool) -> Markup {
    let error = if wrong {
        markup::markup!("\n    <p class=\"error\">That code is not right.</p>")
    } else {
        Markup::default()
    };
    let body = markup::markup!(
        r#"<form class="page" method="post" action="/sign-in">
  <div class="column">
    <h1 class="status">Sign in to your agent</h1>{error}
    <label class="field"><span class="label">Owner code</span><input type="password" name="code" autocomplete="current-password" required></label>
    <p class="note">The code is in the file <b>sign-in-code</b>, in your agent’s data folder.</p>
    <div><button class="btn btn--go">Sign in</button></div>
    <input type="hidden" name="next" value="{next}">
  </div>
</form>"#,
        error,
        next,
    );
    page("Sign in", &body, None)
}

fn message(title: &str, line: &str, link: Option<(&str, &str)>, csrf: Option<&str>) -> Markup {
    let more = link.map_or_else(Markup::default, |(href, label)| {
        markup::markup!(
            r#"
    <div><a class="btn" href="{href}">{label}</a></div>"#,
            href,
            label
        )
    });
    let body = markup::markup!(
        r#"<div class="page">
  <div class="column">
    <h1 class="status">{line}</h1>{more}
  </div>
</div>"#,
        line,
        more,
    );
    page(title, &body, csrf)
}

pub(crate) fn nothing(csrf: &str) -> Markup {
    message(
        "Nothing to decide",
        "There is nothing to decide here.",
        None,
        Some(csrf),
    )
}

pub(crate) fn refused() -> Markup {
    message(
        "Nothing changed",
        "Nothing changed.",
        Some(("/", "Go to your agent")),
        None,
    )
}

pub(crate) fn missing(csrf: &str) -> Markup {
    message(
        "Nothing here",
        "There is nothing here.",
        Some(("/", "See what you share")),
        Some(csrf),
    )
}

pub(crate) mod permission;
pub(crate) mod share;
mod time;
pub use time::ScreenZone;

use crate::domain::Period;

fn period_words(period: Period) -> String {
    let seconds = period.duration().num_seconds();
    let (divisor, unit) = [
        (86400, "day"),
        (3600, "hour"),
        (60, "minute"),
        (1, "second"),
    ]
    .into_iter()
    .find(|(divisor, _)| seconds % divisor == 0)
    .expect("whole seconds");
    let quantity = seconds / divisor;
    let plural = if quantity == 1 { "" } else { "s" };
    format!("{quantity}\u{a0}{unit}{plural}")
}

fn stop_line(company: &str, period: Period) -> Markup {
    let period = period_words(period);
    markup::markup!(
        "When you stop sharing, <b>{company} must stop using the answer within {period}.</b>",
        company,
        period
    )
}

pub(crate) fn back(company: &str, address: &str, csrf: &str) -> Markup {
    let title = format!("Going back to {company}");
    let body = markup::markup!(
        r#"<div class="page">
  <div class="column">
    <h1 class="status">{heading}</h1>
    <div><a class="btn btn--go" href="{address}">Continue</a></div>
  </div>
</div>"#,
        heading = title,
        address,
    );
    page(&title, &body, Some(csrf))
}

pub(crate) fn registration(name: &str, address: &str, id: &str, csrf: &str) -> Markup {
    let body = markup::markup!(
        r#"<form class="page" method="post" action="/openangel/register/{id}">
  <input type="hidden" name="csrf" value="{csrf}">
  <input type="hidden" name="registration" value="{id}">
  <div class="column">
    <h1 class="status">Register this app?</h1>
    <p class="use"><bdi>{name}</bdi> wants to send questions to your agent.</p>
    <p>Registration shares no preferences. You’ll see each question and choose what to share separately.</p>
    <p>Both buttons return you to the app. Continue only if you recognize this address.</p>
    <p class="use"><bdi>{address}</bdi></p>
    <div class="buttons">
      <button class="btn btn--go btn--late" name="decision" value="register">Register app</button>
      <button class="btn btn--late" name="decision" value="decline">Decline</button>
    </div>
  </div>
</form>"#,
        id,
        csrf,
        name,
        address,
    );
    page("Register an app", &body, Some(csrf))
}
