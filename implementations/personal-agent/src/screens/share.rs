use std::collections::BTreeSet;

use crate::{
    domain::{Draft, Exclusion, Permission, Request, Sharing},
    drafting::{PreviewPage, PreviewState, ReadyPreview},
    ports::DraftNote,
    store::Unread,
};

use super::{Markup, ScreenZone, markup::markup, page, period_words, stop_line};

/// While the agent writes, the page opens itself again with one of these queries. `CHANGED` also
/// keeps the notice about a page that was out of date.
pub(crate) const AGAIN: &str = "again";
pub(crate) const CHANGED: &str = "changed";

pub(crate) struct SharePage {
    request: Request,
    older: Option<Permission>,
    changed: bool,
    by_itself: bool,
    state: ShareState,
    mode: Option<Sharing>,
    exclusions: Vec<Exclusion>,
}

pub(crate) struct Selection {
    pub(crate) keep: BTreeSet<usize>,
    pub(crate) mode: Option<Sharing>,
}

enum ShareState {
    Writing,
    Ready {
        preview: ReadyPreview,
        kept: Vec<bool>,
    },
    Failed,
}

pub(crate) struct Rendered {
    pub(crate) body: Markup,
    pub(crate) refresh: Option<String>,
}

impl SharePage {
    pub(crate) fn new(
        preview: PreviewPage,
        selection: Option<Selection>,
        changed: bool,
        by_itself: bool,
    ) -> Option<Self> {
        let mode = selection
            .as_ref()
            .map_or(Some(preview.mode), |selection| selection.mode);
        let state = match preview.state {
            PreviewState::Writing => ShareState::Writing,
            PreviewState::Ready(preview) => {
                let kept = match selection {
                    Some(selection) => preview.draft.kept(&selection.keep)?,
                    None => vec![true; preview.draft.sentences().len()],
                };
                ShareState::Ready { preview, kept }
            }
            PreviewState::Failed => ShareState::Failed,
        };
        Some(Self {
            request: preview.request,
            older: preview.older,
            changed,
            by_itself,
            state,
            mode,
            exclusions: preview.exclusions,
        })
    }
}

pub(crate) fn render(data: &SharePage, zone: ScreenZone, csrf: &str) -> Rendered {
    let request = &data.request;
    let company = request.company.name.as_str();
    let details = &request.details;
    let question = details.question.as_str();
    let purpose = details.purpose.as_str();
    let account = details.account.as_str();
    let id = request.id.as_str();
    let form_value = csrf;
    let lasts = period_words(details.terms.lasts);
    let stop_line = stop_line(request.company.name.as_str(), details.terms.stop_within);
    let once = checked(matches!(data.mode, Some(Sharing::ShareOnce)));
    let current = checked(matches!(
        data.mode,
        Some(Sharing::KeepCurrent | Sharing::KeepCurrentUnseen)
    ));
    let see_first = checked(!matches!(data.mode, Some(Sharing::KeepCurrentUnseen)));
    let (preview, sources) = match &data.state {
        ShareState::Ready { preview, .. } => (
            markup!(
                r#"
  <input type="hidden" name="preview" value="{id}">"#,
                id = &preview.id
            ),
            source_choices(&preview.sources),
        ),
        ShareState::Writing | ShareState::Failed => (Markup::default(), Markup::default()),
    };
    let writing = matches!(data.state, ShareState::Writing);
    // No press led to a page that opened itself again. Its button would come and go if it waited.
    let late = if writing && data.by_itself {
        ""
    } else {
        " btn--late"
    };
    let exclusions = excluded_notes(&data.exclusions, writing);
    let notice = if data.changed {
        markup!(
            r#"
  <p class="error">Nothing was shared yet. This page changed while it was open, so look again before you share.</p>"#
        )
    } else {
        Markup::default()
    };
    let (replaces, older, no_change) = match &data.older {
        Some(older) => (
            markup!(
                r#"
  <input type="hidden" name="replaces" value="{id}">"#,
                id = older.id.as_str()
            ),
            older_line(older, zone, company),
            "nothing changes".to_owned(),
        ),
        None => (
            Markup::default(),
            Markup::default(),
            format!("{company} gets no answer to this question"),
        ),
    };
    struct Panels {
        draft_block: Markup,
        output: Markup,
        nothing_note: &'static str,
        locked: &'static str,
        refresh: Option<String>,
    }
    let Panels {
        draft_block,
        output,
        nothing_note,
        locked,
        refresh,
    } = match &data.state {
        ShareState::Ready { preview, kept } if !kept.is_empty() => Panels {
            draft_block: draft_block(&preview.draft, kept),
            output: output(&preview.draft),
            nothing_note: "Nothing is left to share. Put a sentence back, or don’t share.",
            locked: "",
            refresh: None,
        },
        ShareState::Ready { .. } => Panels {
            draft_block: note("Your agent has nothing to say to this question."),
            output: Markup::default(),
            nothing_note: "There is nothing to share.",
            locked: "",
            refresh: None,
        },
        ShareState::Writing => Panels {
            draft_block: note(
                "Your agent is writing a draft from your notes. This can take a minute. The draft appears here when it is ready.",
            ),
            output: Markup::default(),
            nothing_note: "There is nothing to share yet.",
            locked: " disabled",
            refresh: Some(format!(
                "2; url=?{}",
                if data.changed { CHANGED } else { AGAIN }
            )),
        },
        ShareState::Failed => Panels {
            draft_block: markup!(
                r#"{failed}
          <button class="btn btn--small" name="decision" value="again">Try again</button>"#,
                failed = note(if data.exclusions.is_empty() {
                    "Your agent could not write a draft."
                } else {
                    "Your agent could not write a draft that leaves out those preferences."
                }),
            ),
            output: Markup::default(),
            nothing_note: "There is nothing to share.",
            locked: "",
            refresh: None,
        },
    };
    let body = markup!(
        r###"<form class="page share" method="post" action="/openangel/connect/{id}">
  <button class="guard" name="decision" value="look" tabindex="-1" aria-hidden="true"></button>
  <input type="hidden" name="csrf" value="{form_value}">{preview}{replaces}{notice}

  <section class="request">
    <div class="cell">
      <p class="label">{company} wants to ask</p>
      <h1 class="ask">{question}</h1>
    </div>
    <div class="cell">
      <p class="label">It will use the answer to</p>
      <p class="use">{purpose}</p>
      <p class="use">For the {company} account <b>{account}</b></p>
    </div>
  </section>

  <section class="split">
    <div class="panel panel--keeps">
      <header>Your agent</header>
      <div class="body">
        <div class="sub">
          <p class="label">Draft</p>
          {draft_block}
        </div>{exclusions}{sources}
        <div class="sub">
          <p class="label">Never leaves</p>
          <ul class="hold">
            <li>Your conversations</li>
            <li>Your notes</li>
            <li class="if-removed">That a sentence was removed</li>
          </ul>
        </div>
      </div>
    </div>

    <div class="gate"><i aria-hidden="true"></i><span><span class="once-only">Only this is sent</span><span class="current-only">Only this is sent now</span></span></div>

    <div class="panel panel--sends" hidden>
      <header><span>{company} receives</span><span class="current-only">First version</span></header>
      <div class="body">
        <p class="out if-something">{output}</p>
        <p class="out out--none if-nothing">Nothing</p>
      </div>
    </div>
  </section>

  <section class="decide">
    <fieldset class="opts"{locked}>
      <legend class="label">How long</legend>
      <label class="opt"><input type="radio" name="mode" value="once"{once}><b>Share once</b><span>{company} can use this text for {lasts}. Then the sharing ends.</span></label>
      <label class="opt"><input type="radio" name="mode" value="current"{current}><b>Keep current every {lasts}</b><span>Your agent can write a new text when your preferences change.</span></label>
      <input type="hidden" name="see-first" value="no">
      <label class="opt opt--more current-only"><input type="checkbox" name="see-first" value="yes"{see_first}><b>Show me each new text first</b><span>Without this, {company} can read a new text before you have seen it.</span></label>
    </fieldset>
    <div class="go">
      <p class="terms">{stop_line}</p>{older}
      <div class="buttons">
        <button class="btn btn--go btn--late if-something" name="decision" value="share" hidden>Share</button>
        <button class="btn{late}" name="decision" value="none">Don’t share</button>
      </div>
      <p class="note if-something">If you don’t share, {no_change}.</p>
      <p class="note if-nothing">{nothing_note}</p>
      <p class="note unsupported">This browser cannot show exactly what would be sent. You can still choose not to share.</p>
    </div>
  </section>
</form>"###,
        id,
        form_value,
        preview,
        replaces,
        notice,
        company,
        question,
        purpose,
        account,
        draft_block,
        exclusions,
        sources,
        output,
        locked,
        once,
        current,
        see_first,
        lasts,
        stop_line,
        older,
        late,
        no_change,
        nothing_note,
    );
    Rendered {
        body: page(
            &format!("{} wants to ask", request.company.name.as_str()),
            &body,
            Some(csrf),
        ),
        refresh,
    }
}

/// The person comes back to a request that they said yes to, and the company has not read it.
pub(crate) fn unread(unread: &Unread, issuer: &str, csrf: &str) -> Markup {
    let Unread { id, back } = unread;
    let company = back.company.as_str();
    let title = format!("You already shared an answer with {company}");
    let body = markup!(
        r#"<div class="page">
  <div class="column">
    <h1 class="status">{title}</h1>
    <p>{company} has not read it yet. To finish, go back to {company}. To take the answer back, open what you shared and stop it there.</p>
    <div class="buttons">
      <a class="btn btn--go" href="{address}">Go back to {company}</a>
      <a class="btn" href="/permissions/{id}">See what you shared</a>
    </div>
  </div>
</div>"#,
        title = &title,
        company,
        address = back.url(issuer).as_str(),
        id = id.as_str(),
    );
    page(&title, &body, Some(csrf))
}

fn source_choices(sources: &[DraftNote]) -> Markup {
    if sources.is_empty() {
        return Markup::default();
    }
    let items = Markup::join(sources.iter().map(|source| {
        markup!(r#"<li><label><input class="source-exclude" type="checkbox" name="exclude" value="{number}"><span>{text}</span></label></li>"#, number = source.number.to_string(), text = &source.text)
    }), "\n");
    markup!(
        r#"
        <details class="sources">
          <summary>Leave out a preference</summary>
          <div class="sub">
            <p class="note">Choose notes to keep out of this answer and later updates, then update the preview.</p>
            <ul class="source-choices">{items}</ul>
            <button class="btn btn--small" name="decision" value="redraft">Update preview</button>
          </div>
        </details>"#,
        items
    )
}

fn older_line(older: &Permission, zone: ScreenZone, company: &str) -> Markup {
    let until = match older.ask_by {
        Some(at) => format!("until {}", zone.date(at)),
        None => format!(
            "kept current every {}",
            period_words(older.request.details.terms.lasts)
        ),
    };
    markup!(
        r#"
      <p class="terms">You already share <a href="/permissions/{id}">an answer to this question</a> with {company}, {until}. <b>If you share this one, that one ends.</b></p>"#,
        id = older.id.as_str(),
        company,
        until
    )
}

fn excluded_notes(exclusions: &[Exclusion], writing: bool) -> Markup {
    if exclusions.is_empty() {
        return Markup::default();
    }
    let items = Markup::join(
        exclusions.iter().map(|exclusion| {
            let put_back = if writing {
                Markup::default()
            } else {
                markup!(
                    r#"<button class="btn btn--small" name="put-back" value="{id}" aria-label="Put back: {text}">Put back</button>"#,
                    id = &exclusion.id(),
                    text = exclusion.as_str()
                )
            };
            markup!(
                "<li><span>{text}</span>{put_back}</li>",
                text = exclusion.as_str(),
                put_back
            )
        }),
        "\n",
    );
    markup!(
        r#"
        <div class="sub"><p class="label">Left out of this answer and later updates</p><ul class="sentences">{items}</ul></div>"#,
        items
    )
}

fn note(text: &str) -> Markup {
    markup!(r#"<p class="note">{text}</p>"#, text)
}

fn checked(value: bool) -> &'static str {
    if value { " checked" } else { "" }
}

fn draft_block(draft: &Draft, kept: &[bool]) -> Markup {
    let items = draft.sentences().iter().zip(kept).enumerate().map(|(i, (sentence, keep))| {
        markup!(r#"            <li>
              <input class="keep" type="checkbox" name="keep" value="{i}" id="keep-{i}" aria-label="Send: {sentence}"{checked}>
              <div><span class="sentence">{sentence}</span><span class="label when-removed">Removed</span></div>
              <label class="btn btn--small" for="keep-{i}" aria-hidden="true"><span class="when-kept">Remove</span><span class="when-removed">Put back</span></label>
            </li>"#, i, sentence = sentence.as_str(), checked = checked(*keep))
    });
    let items = Markup::join(items, "\n");
    markup!("<ul class=\"sentences\">\n{items}\n          </ul>", items)
}

fn output(draft: &Draft) -> Markup {
    let sentences = draft.sentences().iter().enumerate().map(|(i, sentence)| {
        markup!(
            r#"<span class="out-{i}">{sentence}</span>"#,
            i,
            sentence = sentence.as_str()
        )
    });
    Markup::join(sentences, " ")
}
