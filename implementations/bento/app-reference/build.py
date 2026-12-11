#!/usr/bin/env python3
"""Writes every page and state of Bento's small app as static HTML.

Bento is the made-up delivery company of the demo. Its app has two pages: lunch today, and
the recommendation settings where a customer connects their own agent. The look is plain on
purpose and unlike the personal agent's screens, so a person can tell at a glance whose page
they are on.

No page carries a script. Every value that is data goes through e().
Run with `python3 -I -B build.py`.
"""
import html
import pathlib

HERE = pathlib.Path(__file__).resolve().parent
e = html.escape
NBSP = " "

ACCOUNT = "ana@mail.example"
QUESTION = "What should we know about your weekday lunch tastes to recommend meals?"
PURPOSE = "Recommend weekday lunches in the Bento app"
AGENT = "http://127.0.0.1:8787"
GO_TO = AGENT + "/openangel/connect/r_Jm4tQ9wZc2Hx"

# name, what it is, price, the words Bento matches against the text it holds
MENU = [
    ("Caesar salad", "Romaine, parmesan, sourdough croutons", "11.00", ("salad",)),
    ("Green curry with jasmine rice", "Thai green curry, chicken, Thai basil", "13.50", ("thai", "curry", "rice")),
    ("Miso ramen", "Noodle soup, soft egg, spring onion", "13.00", ("noodle", "soup", "ramen")),
    ("Tomato soup and grilled cheese", "Tomato soup with a grilled cheese sandwich", "10.50", ("soup", "sandwich", "tomato")),
    ("Chicken katsu sandwich", "Crisp chicken, cabbage, milk bread", "11.50", ("sandwich", "chicken")),
    ("Teriyaki salmon bowl", "Salmon, rice, pickled ginger", "14.00", ("salmon", "rice", "bowl")),
    ("Margherita flatbread", "Tomato, mozzarella, basil", "10.00", ("flatbread", "pizza")),
    ("Falafel wrap", "Falafel, tahini, pickles", "9.50", ("falafel", "wrap")),
]
TODAYS_PICK = 0
TEXT_ONE = "I like Thai curries and noodle soups for lunch."
TEXT_TWO = "These days I prefer soups and sandwiches for weekday lunches."


def page(title, body):
    return f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{e(title)}</title>
<link rel="stylesheet" href="bento.css">
</head>
<body>
<header class="top">
  <a class="brand" href="/">Bento</a>
  <nav><span class="who">{e(ACCOUNT)}</span><a href="/settings">Settings</a></nav>
</header>
<main>
{body}
</main>
</body>
</html>
"""


def lunch(featured, matched=(), holds_text=False):
    name, what, price, _ = MENU[featured]
    plain_line = (
        'The text your agent shared matches nothing on today’s menu. <a href="/settings">See what Bento holds</a>'
        if holds_text
        else 'The same pick for everyone. <a href="/settings">Personalize lunches with my agent</a>'
    )
    if matched:
        why = f"""<p class="tag tag--yours">Picked for you</p>
    <h2>{e(name)}</h2>
    <p class="what">{e(what)}</p>
    <p class="price">{e(price)}</p>
    <p class="why">Matches the text your agent shared: <b>{e(", ".join(matched))}</b>. <a href="/settings">See what Bento holds</a></p>"""
    else:
        why = f"""<p class="tag">Today’s pick</p>
    <h2>{e(name)}</h2>
    <p class="what">{e(what)}</p>
    <p class="price">{e(price)}</p>
    <p class="why">{plain_line}</p>"""
    rows = "\n".join(
        f"""    <li><div><b>{e(n)}</b><span>{e(w)}</span></div><span class="price">{e(p)}</span></li>"""
        for n, w, p, _ in MENU
    )
    return page("Lunch today", f"""<h1>Lunch today</h1>
<section class="pick{' pick--yours' if matched else ''}">
    {why}
</section>
<section>
  <h2 class="small">On the menu</h2>
  <ul class="menu">
{rows}
  </ul>
</section>""")


ASK = f"""<section class="card card--quiet">
  <p class="label">The one question Bento asks</p>
  <p class="quote">{e(QUESTION)}</p>
  <p class="label">What the answer is for</p>
  <p>{e(PURPOSE)}</p>
  <p class="fine">Asked for the account {e(ACCOUNT)}.</p>
</section>"""
CONNECT = """<form method="post" action="/settings/connect"><button class="btn">Personalize lunches with my agent</button></form>"""
CHECK = """<form method="post" action="/settings/check"><button class="btn btn--plain">Check now</button></form>"""
OPEN_AGENT = f'<p class="fine">To change or stop what you share, <a href="{e(AGENT)}/">open your agent</a>. Bento cannot do that for you.</p>'


def settings(card, notice=None):
    said = f'<p class="notice">{e(notice)}</p>\n' if notice else ""
    return page("Lunch recommendations", f"""<h1>Lunch recommendations</h1>
{said}{card}
{ASK}""")


def none_card(lead="Bento shows you the same picks as everyone."):
    return f"""<section class="card">
  <h2>Not personalized</h2>
  <p>{e(lead)}</p>
  <p>Your own agent can tell Bento what you like for lunch. It shows you the answer first, and Bento gets only the text you approve.</p>
  {CONNECT}
</section>"""


WAITING = f"""<section class="card">
  <h2>Waiting for your answer</h2>
  <p>Your agent is showing you Bento’s question. Bento has received nothing yet.</p>
  <div class="row"><a class="btn" href="{e(GO_TO)}">Continue at your agent</a>
  <form method="post" action="/settings/connect"><button class="btn btn--plain">Start over</button></form></div>
</section>"""

FINISHING = f"""<section class="card">
  <h2>Finishing the connection</h2>
  <p>You answered at your agent. Bento has not been able to fetch the answer yet. Check now tries again.</p>
  {CHECK}
</section>"""


def active(text, version, use_by, problem=None):
    trouble = f'\n  <p class="notice">{e(problem)}</p>' if problem else ""
    return f"""<section class="card">
  <h2>Personalized with your agent</h2>
  <p class="label">The text Bento holds</p>
  <blockquote class="held">{e(text)}</blockquote>
  <p class="fine">Version {e(str(version))}. Bento asks your agent again before <b>{e(use_by)}</b>. Without an answer by then, Bento deletes this text.</p>{trouble}
  {CHECK}
  {OPEN_AGENT}
</section>"""


CLEARED = f"""<section class="card">
  <h2>Connected, with nothing shared</h2>
  <p>Your agent shares no text right now. Bento holds none and shows you the same picks as everyone.</p>
  {CHECK}
  {OPEN_AGENT}
</section>"""

RAN_OUT = f"""<section class="card">
  <h2>Waiting for your agent</h2>
  <p>The text Bento held ran out before your agent answered again. Bento holds none now and shows you the same picks as everyone.</p>
  {CHECK}
  {OPEN_AGENT}
</section>"""

def error(heading, message):
    return page(heading, f"""<h1>{e(heading)}</h1>
<section class="card">
  <p>{e(message)}</p>
  <p class="fine"><a href="/">Lunch today</a> or <a href="/settings">your lunch recommendations</a>.</p>
</section>""")


def bare(heading, message):
    """A page for a request made under another host name: no account, no link and no stylesheet, so that whoever asks learns nothing."""
    return f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{e(heading)}</title>
</head>
<body>
<h1>{e(heading)}</h1>
<p>{e(message)}</p>
</body>
</html>
"""


USE_BY = "Thu 10 Dec, 12:06"
PAGES = {
    "lunch.html": lunch(1, ("Thai", "curries")),
    "lunch-second.html": lunch(3, ("soups", "sandwiches")),
    "lunch-plain.html": lunch(TODAYS_PICK),
    "lunch-no-match.html": lunch(TODAYS_PICK, holds_text=True),
    "settings-none.html": settings(none_card()),
    "settings-waiting.html": settings(WAITING),
    "settings-finishing.html": settings(FINISHING),
    "settings-active.html": settings(active(TEXT_ONE, 1, USE_BY)),
    "settings-unanswered.html": settings(active(
        TEXT_ONE, 1, USE_BY, problem="Bento could not reach your agent just now. It keeps this text until the time above.")),
    "settings-long.html": settings(active("m" * 400 + " " + "I avoid " + "x" * 200 + ".", 12, USE_BY)),
    "settings-markup.html": settings(active('I like <i>curry</i> & "soup". <script>alert(1)</script>', 2, USE_BY)),
    "settings-cleared.html": settings(CLEARED),
    "settings-ran-out.html": settings(RAN_OUT),
    "settings-revoked.html": settings(none_card("You stopped sharing. Bento deleted the text it held.")),
    "settings-expired.html": settings(none_card("The sharing ended. Bento deleted the text it held.")),
    "settings-not-shared.html": settings(none_card(), notice="You chose not to share. Bento received nothing."),
    "settings-unreachable.html": settings(none_card(), notice="Bento could not reach your agent. Nothing was sent. Try again in a moment."),
    "settings-refused.html": settings(none_card(), notice="Your agent did not confirm the connection. Bento received nothing."),
    "settings-gone.html": settings(none_card("Your agent no longer knows this connection. Bento holds no text.")),
    "settings-ran-out-unreachable.html": settings(
        RAN_OUT, notice="Bento could not reach your agent just now. Try again in a moment."),
    "settings-cleared-unreachable.html": settings(
        CLEARED, notice="Bento could not reach your agent just now. Try again in a moment."),
    "error-not-found.html": error("Page not found", "There is nothing at this address."),
    "error-not-allowed.html": error("Not here", "This address does not take that kind of request."),
    "error-not-accepted.html": error("Not accepted", "Bento does not act on a request that comes from another site."),
    "error-wrong-address.html": bare("Not this address", "Bento answers only at its own address."),
    "error-failed.html": error("Something went wrong", "Bento could not finish that. Nothing more was done. Try again in a moment."),
}

for name, text in PAGES.items():
    assert "<script" not in text and "&nbsp;" not in text
    (HERE / name).write_text(text, encoding="utf-8")
print(len(PAGES), "pages written")
