import { html, join, NOTHING } from './html.ts';
import type { Markup } from './html.ts';
import type { Dish } from './menu.ts';
import type { Pick } from './pick.ts';
import type { Instant } from '../../../sdks/typescript/src/core/time.ts';

/** What the pages say that is not about the customer's state. */
export type Site = {
	readonly account: string;
	readonly question: string;
	readonly purpose: string;
	/** Where the customer's own agent can be opened, or null when Bento has no address it may link to. */
	readonly agentUrl: string | null;
};

export type Notice = 'not-shared' | 'refused' | 'unreachable' | 'check-unreachable';

/** A notice comes from this list, chosen by a word Bento set in a cookie of its own. The word is never shown. */
export const NOTICES: Readonly<Record<Notice, string>> = {
	'not-shared': 'You chose not to share. Bento received nothing.',
	refused: 'Your agent did not confirm the connection. Bento received nothing.',
	unreachable: 'Bento could not reach your agent. Nothing was sent. Try again in a moment.',
	'check-unreachable': 'Bento could not reach your agent just now. Try again in a moment.',
};

const NOTICE_WORDS: readonly Notice[] = ['not-shared', 'refused', 'unreachable', 'check-unreachable'];

export function noticeFor(word: string | null): Notice | null {
	return NOTICE_WORDS.find((notice) => notice === word) ?? null;
}

export type HeldText = { readonly text: string; readonly version: number; readonly useBy: Instant };

export type SettingsPage =
	| { readonly kind: 'none' }
	| { readonly kind: 'revoked' }
	| { readonly kind: 'expired' }
	| { readonly kind: 'ran-out' }
	| { readonly kind: 'gone' }
	| { readonly kind: 'waiting'; readonly goTo: string }
	| { readonly kind: 'finishing' }
	| ({ readonly kind: 'active' } & HeldText)
	| ({ readonly kind: 'unanswered' } & HeldText)
	| { readonly kind: 'cleared' };

export type LunchPage = { readonly pick: Pick; readonly holdsText: boolean };

const DAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

/** `Thu 10 Dec, 12:06`, in the time zone of the process. The minute is cut, never rounded up. */
export function formatLocal(instant: Instant): string {
	const date = new Date(instant);
	const two = (n: number): string => String(n).padStart(2, '0');
	return `${DAYS[date.getDay()]} ${date.getDate()} ${MONTHS[date.getMonth()]}, ${two(date.getHours())}:${two(date.getMinutes())}`;
}

function layout(site: Site, title: string, body: Markup): string {
	return html`<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${title}</title>
<link rel="stylesheet" href="bento.css">
</head>
<body>
<header class="top">
  <a class="brand" href="/">Bento</a>
  <nav><span class="who">${site.account}</span><a href="/settings">Settings</a></nav>
</header>
<main>
${body}
</main>
</body>
</html>
`.text;
}

export function lunchPage(site: Site, menu: readonly Dish[], lunch: LunchPage): string {
	const { dish, matched } = lunch.pick;
	const facts = html`    <h2>${dish.name}</h2>
    <p class="what">${dish.what}</p>
    <p class="price">${dish.price}</p>`;
	const yours = matched.length > 0;
	const holds = html`The text your agent shared matches nothing on today’s menu. <a href="/settings">See what Bento holds</a>`;
	const personalize = html`The same pick for everyone. <a href="/settings">Personalize lunches with my agent</a>`;
	const why = yours
		? html`<p class="tag tag--yours">Picked for you</p>
${facts}
    <p class="why">Matches the text your agent shared: <b>${matched.join(', ')}</b>. <a href="/settings">See what Bento holds</a></p>`
		: html`<p class="tag">Today’s pick</p>
${facts}
    <p class="why">${lunch.holdsText ? holds : personalize}</p>`;
	const rows = join(
		menu.map(
			(item) =>
				html`    <li><div><b>${item.name}</b><span>${item.what}</span></div><span class="price">${item.price}</span></li>`,
		),
		html`\n`,
	);
	return layout(
		site,
		'Lunch today',
		html`<h1>Lunch today</h1>
<section class="pick${yours ? ' pick--yours' : ''}">
    ${why}
</section>
<section>
  <h2 class="small">On the menu</h2>
  <ul class="menu">
${rows}
  </ul>
</section>`,
	);
}

const CONNECT = html`<form method="post" action="/settings/connect"><button class="btn">Personalize lunches with my agent</button></form>`;
const CHECK = html`<form method="post" action="/settings/check"><button class="btn btn--plain">Check now</button></form>`;

function openAgent(site: Site): Markup {
	const link = site.agentUrl === null ? html`open your agent` : html`<a href="${site.agentUrl}/">open your agent</a>`;
	return html`<p class="fine">To change or stop what you share, ${link}. Bento cannot do that for you.</p>`;
}

function ask(site: Site): Markup {
	return html`<section class="card card--quiet">
  <p class="label">The one question Bento asks</p>
  <p class="quote">${site.question}</p>
  <p class="label">What the answer is for</p>
  <p>${site.purpose}</p>
  <p class="fine">Asked for the account ${site.account}.</p>
</section>`;
}

function notPersonalized(lead: string): Markup {
	return html`<section class="card">
  <h2>Not personalized</h2>
  <p>${lead}</p>
  <p>Your own agent can tell Bento what you like for lunch. It shows you the answer first, and Bento gets only the text you approve.</p>
  ${CONNECT}
</section>`;
}

function holding(site: Site, held: HeldText, problem: string | null): Markup {
	const trouble = problem === null ? NOTHING : html`\n  <p class="notice">${problem}</p>`;
	return html`<section class="card">
  <h2>Personalized with your agent</h2>
  <p class="label">The text Bento holds</p>
  <blockquote class="held">${held.text}</blockquote>
  <p class="fine">Version ${held.version}. Bento asks your agent again before <b>${formatLocal(held.useBy)}</b>. Without an answer by then, Bento deletes this text.</p>${trouble}
  ${CHECK}
  ${openAgent(site)}
</section>`;
}

const UNANSWERED = 'Bento could not reach your agent just now. It keeps this text until the time above.';

function card(site: Site, page: SettingsPage): Markup {
	switch (page.kind) {
		case 'none':
			return notPersonalized('Bento shows you the same picks as everyone.');
		case 'revoked':
			return notPersonalized('You stopped sharing. Bento deleted the text it held.');
		case 'expired':
			return notPersonalized('The sharing ended. Bento deleted the text it held.');
		case 'gone':
			return notPersonalized('Your agent no longer knows this connection. Bento holds no text.');
		case 'ran-out':
			return html`<section class="card">
  <h2>Waiting for your agent</h2>
  <p>The text Bento held ran out before your agent answered again. Bento holds none now and shows you the same picks as everyone.</p>
  ${CHECK}
  ${openAgent(site)}
</section>`;
		case 'waiting':
			return html`<section class="card">
  <h2>Waiting for your answer</h2>
  <p>Your agent is showing you Bento’s question. Bento has received nothing yet.</p>
  <div class="row"><a class="btn" href="${page.goTo}">Continue at your agent</a>
  <form method="post" action="/settings/connect"><button class="btn btn--plain">Start over</button></form></div>
</section>`;
		case 'finishing':
			return html`<section class="card">
  <h2>Finishing the connection</h2>
  <p>You answered at your agent. Bento has not been able to fetch the answer yet. Check now tries again.</p>
  ${CHECK}
</section>`;
		case 'active':
			return holding(site, page, null);
		case 'unanswered':
			return holding(site, page, UNANSWERED);
		case 'cleared':
			return html`<section class="card">
  <h2>Connected, with nothing shared</h2>
  <p>Your agent shares no text right now. Bento holds none and shows you the same picks as everyone.</p>
  ${CHECK}
  ${openAgent(site)}
</section>`;
	}
}

/** The page for a request made under another host name: no account, no link and no stylesheet, so that whoever asks learns nothing. */
export function barePage(heading: string, message: string): string {
	return html`<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${heading}</title>
</head>
<body>
<h1>${heading}</h1>
<p>${message}</p>
</body>
</html>
`.text;
}

/** What a customer sees when Bento cannot do what a link or a button asked: a plain page in the look of the app. */
export function errorPage(site: Site, heading: string, message: string): string {
	return layout(
		site,
		heading,
		html`<h1>${heading}</h1>
<section class="card">
  <p>${message}</p>
  <p class="fine"><a href="/">Lunch today</a> or <a href="/settings">your lunch recommendations</a>.</p>
</section>`,
	);
}

export function settingsPage(site: Site, page: SettingsPage, notice: Notice | null): string {
	const said = notice === null ? NOTHING : html`<p class="notice">${NOTICES[notice]}</p>\n`;
	return layout(
		site,
		'Lunch recommendations',
		html`<h1>Lunch recommendations</h1>
${said}${card(site, page)}
${ask(site)}`,
	);
}
