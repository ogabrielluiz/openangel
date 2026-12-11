use crate::{
    domain::HoldReason,
    domain::{Period, Permission, PermissionState, PrivateNote, Timestamp, VersionNumber},
    store::{HeldText, PermissionFacts, ReadRecord, Standing},
};

use super::{Markup, ScreenZone, markup::markup, page, period_words, stop_line};

fn title(state: PermissionState, lasts: Period, zone: ScreenZone) -> String {
    match state {
        PermissionState::KeepingCurrent => format!("Keeping current every {}", period_words(lasts)),
        PermissionState::SharedOnce(at) => format!("Shared once until {}", zone.date(at)),
        PermissionState::Stopped(_) => "You stopped sharing".into(),
        PermissionState::Ended(at) => format!("Ended on {}", zone.date(at)),
    }
}

pub(crate) fn home(
    permissions: &[Permission],
    now: Timestamp,
    zone: ScreenZone,
    csrf: &str,
    notes: &[PrivateNote],
    refused: bool,
    test_actions: bool,
) -> Markup {
    let warning = if test_actions {
        markup!(r#"<p class="error">Test actions are on. Scripts can make sharing decisions.</p>"#)
    } else {
        Markup::default()
    };
    let inner = if permissions.is_empty() {
        markup!(r#"<p class="note">You share nothing with any company.</p>"#)
    } else {
        let rows = permissions.iter().rev().map(|permission| {
            let state = title(permission.state(now), permission.request.details.terms.lasts, zone);
            markup!(r#"      <li><a href="/permissions/{id}"><b>{company}</b><span>{state}</span></a></li>
"#, id = permission.id.as_str(), company = permission.request.company.name.as_str(), state)
        });
        let rows = Markup::join(rows, "");
        markup!("<ul class=\"list\">\n{rows}    </ul>", rows)
    };
    let error = if refused {
        markup!(
            "\n    <p class=\"error\">A note is one line, with something in it and no more than 500 characters.</p>"
        )
    } else {
        Markup::default()
    };
    let notes = if notes.is_empty() {
        markup!(r#"<p class="note">Your agent has no notes yet.</p>"#)
    } else {
        let rows = Markup::join(
            notes
                .iter()
                .rev()
                .map(|note| markup!("      <li>{text}</li>\n", text = &note.text)),
            "",
        );
        markup!("<ul class=\"hold\">\n{rows}    </ul>", rows)
    };
    let body = markup!(
        r#"<div class="page">{warning}
  <section class="sub">
    <p class="label">Shared with</p>
    {inner}
  </section>
  <form class="column" method="post" action="/notes">
    <input type="hidden" name="csrf" value="{csrf}">{error}
    <label class="field"><span class="label">Tell your agent</span><input type="text" name="text" maxlength="500" required></label>
    <p class="note">Your agent keeps this as a note. Where you keep an answer current, a note that answers the company’s question can appear in a later version.</p>
    <div><button class="btn">Keep this note</button></div>
  </form>
  <section class="sub">
    <p class="label">Your notes, newest first</p>
    {notes}
  </section>
</div>"#,
        warning,
        inner,
        csrf,
        error,
        notes,
    );
    page("What you share", &body, Some(csrf))
}

pub(crate) fn render(data: &PermissionFacts, zone: ScreenZone, csrf: &str) -> Markup {
    let permission = &data.permission;
    let request = &permission.request;
    let company = request.company.name.as_str();
    let details = &request.details;
    let question = details.question.as_str();
    let account = details.account.as_str();
    let removed = Markup::join(
        data.removed.iter().map(|sentence| {
            markup!(
                r#"
            <li><s>{sentence}</s><small>Left out when you shared</small></li>"#,
                sentence = sentence.as_str()
            )
        }),
        "",
    );
    let state = permission.state(data.now);
    let raw_title = title(state, details.terms.lasts, zone);
    let (panels, decide) = match state {
        PermissionState::KeepingCurrent | PermissionState::SharedOnce(_) => {
            (Panels::holding(data, zone), stop(permission, csrf))
        }
        PermissionState::Stopped(at) => (
            Panels::empty(format!(
                "You stopped on {}. {} had to stop using the answer within {}.",
                zone.time(at),
                request.company.name.as_str(),
                period_words(details.terms.stop_within),
            )),
            Markup::default(),
        ),
        PermissionState::Ended(_) => (
            Panels::empty(format!(
                "This was shared once, for {}.",
                period_words(details.terms.lasts)
            )),
            Markup::default(),
        ),
    };
    let Panels {
        out,
        version,
        gate,
        note,
    } = panels;
    let held = data.held.as_ref().map_or_else(Markup::default, |held| {
        held_form(held, permission.id.as_str(), company, csrf)
    });
    let read_block = read_block(&data.reads, company, zone);
    let body = markup!(
        r#"<div class="page">
  <section class="request">
    <div class="cell">
      <p class="label">{company}</p>
      <h1 class="status">{title}</h1>
      <p class="use">{question}</p>
      <p class="use">For the {company} account <b>{account}</b></p>
    </div>
  </section>

  <section class="split">
    <div class="panel panel--keeps">
      <header>Your agent</header>
      <div class="body">{held}
        <div class="sub">
          <p class="label">Never leaves</p>
          <ul class="hold">
            <li>Your conversations</li>
            <li>Your notes</li>{removed}
          </ul>
        </div>
      </div>
    </div>

    <div class="gate"><i aria-hidden="true"></i><span>{gate}</span></div>

    <div class="side">
      <div class="panel panel--sends">
        <header><span>{company} can read now</span>{version}</header>
        <div class="body">
          {out}
        </div>
      </div>
      <div class="record">{note}
        <div class="sub">
          {read_block}
        </div>
      </div>
    </div>
  </section>{decide}
</div>"#,
        company,
        title = raw_title,
        question,
        account,
        removed,
        gate,
        version,
        out,
        note,
        read_block,
        held,
        decide,
    );
    page(
        &format!("{}: {raw_title}", request.company.name.as_str()),
        &body,
        Some(csrf),
    )
}

struct Panels {
    out: Markup,
    version: Markup,
    gate: &'static str,
    note: Markup,
}

impl Panels {
    fn holding(data: &PermissionFacts, zone: ScreenZone) -> Self {
        if let Standing::Answer {
            version: answer, ..
        } = &data.standing
        {
            let sent = data
                .reads
                .first()
                .is_some_and(|read| read.version == Some(answer.version));
            let text = answer.text.as_str();
            let version = label(Some(answer.version));
            Self {
                out: markup!(r#"<p class="out">{text}</p>"#, text),
                version: markup!("<span>{version}</span>", version),
                gate: if sent {
                    "Only this was sent"
                } else {
                    "Only this can be sent"
                },
                note: Markup::default(),
            }
        } else {
            let Standing::Aside { at } = data.standing else {
                unreachable!("standing is either an answer or set aside")
            };
            let at = zone.time(at);
            let note = format!("You set the answer aside on {at}.");
            Self::empty(note)
        }
    }

    fn empty(note: String) -> Self {
        let note = markup!(
            r#"
        <p class="note">{note}</p>"#,
            note
        );
        Self {
            out: markup!(r#"<p class="out out--none">Nothing</p>"#),
            version: Markup::default(),
            gate: "Nothing is sent",
            note,
        }
    }
}

fn stop(permission: &Permission, csrf: &str) -> Markup {
    let id = permission.id.as_str();
    let terms = stop_line(
        permission.request.company.name.as_str(),
        permission.request.details.terms.stop_within,
    );
    markup!(
        r#"

  <section class="decide">
    <p class="terms">{terms}</p>
    <form class="buttons" method="post" action="/permissions/{id}/stop"><input type="hidden" name="csrf" value="{csrf}"><button class="btn btn--go">Stop sharing</button></form>
  </section>"#,
        terms,
        id,
        csrf,
    )
}

fn read_block(reads: &[ReadRecord], company: &str, zone: ScreenZone) -> Markup {
    if reads.is_empty() {
        return markup!(
            r#"<p class="note">{company} has not read it yet.</p>"#,
            company
        );
    }
    let rows = reads.iter().map(|read| {
        markup!(
            r#"            <li><time>{time}</time><span>{value}</span></li>"#,
            time = zone.time(read.at),
            value = label(read.version)
        )
    });
    let rows = Markup::join(rows, "\n");
    markup!(
        r#"<p class="label">The last times {company} read it</p>
          <ul class="reads">
{rows}
          </ul>"#,
        company,
        rows,
    )
}

fn label(version: Option<VersionNumber>) -> String {
    version.map_or_else(|| "Nothing".into(), |n| format!("Version {}", n.0))
}

fn held_form(held: &HeldText, permission: &str, company: &str, csrf: &str) -> Markup {
    let id = held.id.as_str();
    let text = held.text.as_str();
    let why = match held.reason {
        HoldReason::Unsure => format!(
            "Your agent is not sure this leaves out what you removed. {company} gets it only if you send it."
        ),
        HoldReason::Typed => {
            "You wrote an answer yourself, so your agent asks before it sends a new one.".to_owned()
        }
        HoldReason::PersonAside => {
            "You set the answer aside, so your agent asks before it sends a new one.".to_owned()
        }
        HoldReason::WithoutNote => format!(
            "Your agent wrote this without one of the notes your answer comes from. {company} gets it only if you send it."
        ),
    };
    markup!(
        r#"
        <form class="sub" method="post" action="/permissions/{permission}/held">
          <input type="hidden" name="csrf" value="{csrf}">
          <input type="hidden" name="text" value="{id}">
          <p class="label">Waiting for you</p>
          <p class="use">{text}</p>
          <p class="note">{why}</p>
          <div class="buttons">
            <button class="btn btn--small" name="held" value="send">Send to {company}</button>
            <button class="btn btn--small" name="held" value="drop">Don’t send</button>
          </div>
        </form>"#,
        permission,
        csrf,
        id,
        text,
        why,
        company
    )
}
