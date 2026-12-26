use crate::{
    domain::HoldReason,
    domain::{
        Period, Permission, PermissionId, PermissionState, PrivateNote, Timestamp, VersionNumber,
    },
    store::{HeldText, PermissionFacts, ReadRecord, Standing},
};

use super::{Markup, ScreenZone, markup::markup, message, page, period_words, stop_line};

pub(crate) const STOPPED: &str = "You stopped sharing.";
pub(crate) const NO_LONGER_WAITING: &str =
    "Nothing was sent, because that text was no longer waiting for you.";
pub(crate) const STAYS_OUT: &str = "Your agent will not use that text from now on.";
pub(crate) const ALREADY_SENT: &str =
    "You are sharing that text now. To take it back, stop sharing.";
pub(crate) const NOT_SAVED: &str =
    "That text was not sent, because your agent could not save your choice.";
pub(crate) const NOTHING_STOPPED: &str = "Nothing was stopped, because this one had already ended. To stop sharing, open your newer answer and stop it there.";
const SEE_NEWER: &str = "See your newer answer to this question";

fn title(state: PermissionState, lasts: Period, zone: ScreenZone) -> String {
    match state {
        PermissionState::KeepingCurrent => format!("Keeping current every {}", period_words(lasts)),
        PermissionState::SharedOnce(at) => format!("Shared once until {}", zone.date(at)),
        PermissionState::Stopped(_) => "You stopped sharing".into(),
        PermissionState::Replaced(at) => format!("Replaced on {}", zone.date(at)),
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
            let state = if permission.waiting.is_some() {
                markup!(r#"<span class="waits">A text is waiting for you</span>"#)
            } else {
                let title = title(
                    permission.state(now),
                    permission.request.details.terms.lasts,
                    zone,
                );
                markup!("<span>{title}</span>", title)
            };
            markup!(
                r#"      <li><a href="/permissions/{id}"><b>{company}</b>{state}</a></li>
"#,
                id = permission.id.as_str(),
                company = permission.request.company.name.as_str(),
                state
            )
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

pub(crate) fn render(
    data: &PermissionFacts,
    zone: ScreenZone,
    csrf: &str,
    notice: Option<&str>,
) -> Markup {
    let notice = notice.map_or_else(Markup::default, |line| {
        markup!(
            r#"
  <p class="error">{line}</p>"#,
            line
        )
    });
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
    let sees_first = sees_first(state, permission.sends_unseen, company);
    let (panels, decide) = match state {
        PermissionState::KeepingCurrent | PermissionState::SharedOnce(_) => {
            (Panels::holding(data, company, zone), stop(permission, csrf))
        }
        PermissionState::Stopped(at) => {
            let note = format!(
                "You stopped on {}. {company} had to stop using the answer within {}.",
                zone.time(at),
                period_words(details.terms.stop_within),
            );
            (Panels::ended(data, note), Markup::default())
        }
        PermissionState::Replaced(at) => {
            let note = format!(
                "You shared an answer to this question again on {}, so this one ended. {company} had to stop using it within {}.",
                zone.time(at),
                period_words(details.terms.stop_within),
            );
            (Panels::ended(data, note), Markup::default())
        }
        PermissionState::Ended(_) => {
            let lasts = period_words(details.terms.lasts);
            let note = format!("This was shared once, for {lasts}.");
            (Panels::ended(data, note), Markup::default())
        }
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
        r#"<div class="page">{notice}
  <section class="request">
    <div class="cell">
      <p class="label">{company}</p>
      <h1 class="status">{title}</h1>
      <p class="use">{question}</p>
      <p class="use">For the {company} account <b>{account}</b></p>{sees_first}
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
        notice,
        sees_first,
    );
    page(
        &format!("{}: {raw_title}", request.company.name.as_str()),
        &body,
        Some(csrf),
    )
}

/// What came of a press, when there is no permission page to say it on.
pub(crate) fn outcome(line: &str, newer: Option<&PermissionId>, csrf: &str) -> Markup {
    let newer = newer.map(|id| format!("/permissions/{}", id.as_str()));
    let link = match &newer {
        Some(path) => (path.as_str(), SEE_NEWER),
        None => ("/", "See what you share"),
    };
    message(line, line, Some(link), Some(csrf))
}

struct Panels {
    out: Markup,
    version: Markup,
    gate: &'static str,
    note: Markup,
}

impl Panels {
    fn holding(data: &PermissionFacts, company: &str, zone: ScreenZone) -> Self {
        let answer = match &data.standing {
            Standing::Answer { version, .. } => version,
            Standing::Aside { at } => {
                let at = zone.time(*at);
                return Self::empty(format!("You set the answer aside on {at}."));
            }
            Standing::NewestLost => {
                return Self::empty(format!("{company} gets no answer until you choose."));
            }
        };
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
    }

    /// The company can still read another answer, if the person shared one after this.
    fn ended(data: &PermissionFacts, note: String) -> Self {
        let empty = Self::empty(note);
        let Some(newer) = &data.newer else {
            return empty;
        };
        Self {
            out: markup!(
                r#"<p class="out"><a href="/permissions/{id}">{label}</a></p>"#,
                id = newer.id.as_str(),
                label = SEE_NEWER
            ),
            gate: "This one ended",
            ..empty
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

fn sees_first(state: PermissionState, sends_unseen: bool, company: &str) -> Markup {
    if !matches!(state, PermissionState::KeepingCurrent) {
        return Markup::default();
    }
    if sends_unseen {
        markup!(
            r#"
      <p class="use">{company} can read a new text before you have seen it.</p>"#,
            company
        )
    } else {
        markup!(
            r#"
      <p class="use">You see each new text before {company} can read it.</p>"#,
            company
        )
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
    <form class="buttons" method="post" action="/permissions/{id}/stop"><input type="hidden" name="csrf" value="{csrf}"><button class="btn btn--go btn--late">Stop sharing</button></form>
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
        HoldReason::Unseen => format!("{company} gets it only if you send it."),
        HoldReason::NewestLost => {
            "Your agent lost your newest text. This is the last one it has. If you don’t send it, your answer is set aside.".to_owned()
        }
    };
    let no = match held.reason {
        HoldReason::NewestLost => "aside",
        _ => "drop",
    };
    markup!(
        r#"
        <form class="sub" method="post" action="/permissions/{permission}/held">
          <input type="hidden" name="csrf" value="{csrf}">
          <input type="hidden" name="text" value="{id}">
          <input type="hidden" name="words" value="{text}">
          <input type="hidden" name="newest-note" value="{newest_note}">
          <p class="label">Waiting for you</p>
          <p class="use">{text}</p>
          <p class="note">{why}</p>
          <div class="buttons">
            <button class="btn btn--small btn--late" name="held" value="send" hidden>Send to {company}</button>
            <button class="btn btn--small btn--late" name="held" value="{no}" hidden>Don’t send</button>
          </div>
          <p class="note unstyled">Part of this page did not load. Open it again to choose.</p>
        </form>"#,
        permission,
        csrf,
        id,
        text,
        newest_note = held.newest_note.to_string(),
        why,
        company,
        no
    )
}
