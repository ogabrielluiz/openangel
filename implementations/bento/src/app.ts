import { isGone } from '../../../sdks/typescript/src/core/agent.ts';
import type { Agent, View } from '../../../sdks/typescript/src/core/agent.ts';
import { MENU, TODAYS_PICK } from './menu.ts';
import { barePage, errorPage, lunchPage, noticeFor, settingsPage } from './pages.ts';
import type { LunchPage, Notice, SettingsPage, Site } from './pages.ts';
import { pickDish } from './pick.ts';
import type { Errors, Reply, Request, Route, Surface } from './server.ts';
import { cookieValues, setCookie } from './cookies.ts';
import { sessionCookie, sessionsIn } from './session.ts';

const SECURITY: Readonly<Record<string, string>> = {
	'content-security-policy': "default-src 'none'; style-src 'self'; base-uri 'none'; frame-ancestors 'none'",
	'x-content-type-options': 'nosniff',
	'referrer-policy': 'no-referrer',
	'cache-control': 'no-store',
};

function page(body: string, extra: Readonly<Record<string, string>> = {}): Reply {
	return { status: 200, type: 'text/html; charset=utf-8', headers: { ...SECURITY, ...extra }, body };
}

/**
 * A notice is carried from the act that caused it to the page that shows it by a cookie Bento sets on the redirect
 * and takes back when the page is shown, so it is shown once. No address can bring one up, and no script is needed.
 */
const NOTICE_COOKIE = 'bento_notice';
const NOTICE_SECONDS = 120;
const NOTICE_PATH = '/settings';

function redirectWithNotice(notice: Notice): Reply {
	return redirect('/settings', { 'set-cookie': setCookie(NOTICE_COOKIE, notice, { path: NOTICE_PATH, maxAge: NOTICE_SECONDS }) });
}

/** The notice waiting in the cookie, and the header that takes the cookie back (none when there was no cookie). */
function takeNotice(request: Request): { notice: Notice | null; extra: Readonly<Record<string, string>> } {
	const waiting = cookieValues(request.headers.cookie, NOTICE_COOKIE);
	if (waiting.length === 0) return { notice: null, extra: {} };
	const notice = waiting.map(noticeFor).find((word) => word !== null) ?? null;
	return { notice, extra: { 'set-cookie': setCookie(NOTICE_COOKIE, '', { path: NOTICE_PATH, maxAge: 0 }) } };
}

function redirect(location: string, extra: Readonly<Record<string, string>> = {}): Reply {
	return { status: 303, type: 'text/plain; charset=utf-8', headers: { ...SECURITY, location, ...extra }, body: '' };
}

function errorReply(site: Site, status: number, heading: string, message: string, extra: Readonly<Record<string, string>> = {}): Reply {
	return { status, type: 'text/html; charset=utf-8', headers: { ...SECURITY, ...extra }, body: errorPage(site, heading, message) };
}

/** What a customer is told when something goes wrong: a page in the look of the app, with the same headers as any page. */
export function appErrors(site: Site): Errors {
	return {
		notFound: () => errorReply(site, 404, 'Page not found', 'There is nothing at this address.'),
		notAllowed: (allow) => errorReply(site, 405, 'Not here', 'This address does not take that kind of request.', { allow }),
		failed: () => errorReply(site, 500, 'Something went wrong', 'Bento could not finish that. Nothing more was done. Try again in a moment.'),
		fromElsewhere: () => errorReply(site, 403, 'Not accepted', 'Bento does not act on a request that comes from another site.'),
		wrongAddress: () => ({
			status: 421,
			type: 'text/html; charset=utf-8',
			headers: { ...SECURITY },
			body: barePage('Not this address', 'Bento answers only at its own address.'),
		}),
	};
}

/**
 * The page of the customer's state. An open attempt decides, whatever an older permission was. A text that ran out
 * while the sharing stands is not the same page as a sharing that ended: only the first can be checked again.
 */
export function settingsPageOf(view: View): SettingsPage {
	const { attempt, permission } = view;
	if (attempt.kind === 'awaiting-browser') return { kind: 'waiting', goTo: attempt.goTo };
	if (attempt.kind === 'awaiting-first-read') return { kind: 'finishing' };
	if (isGone(permission, view.reads)) return { kind: 'gone' };
	const held = permission?.held;
	switch (held?.kind) {
		case undefined:
		case 'none':
			return { kind: 'none' };
		case 'active':
			return { kind: view.reads.lastUsable ? 'active' : 'unanswered', text: held.text, version: held.version, useBy: held.useBy };
		case 'cleared':
			return { kind: 'cleared' };
		case 'revoked':
			return { kind: 'revoked' };
		case 'expired':
			return { kind: held.over ? 'expired' : 'ran-out' };
	}
}

/**
 * A Check now that got no answer sets the notice whatever Bento holds, and the page decides whether it adds anything.
 * Two pages have no word for a failed read (`ran-out`, `cleared`). The others say it themselves (`unanswered`,
 * `finishing`) or say something else (`gone`, after a 404).
 */
function noticeShownOn(notice: Notice | null, page: SettingsPage): Notice | null {
	const silent = page.kind !== 'ran-out' && page.kind !== 'cleared';
	return notice === 'check-unreachable' && silent ? null : notice;
}

export function lunchPageOf(view: View): LunchPage {
	const held = view.permission?.held;
	const text = held?.kind === 'active' ? held.text : null;
	return { pick: pickDish(MENU, TODAYS_PICK, text), holdsText: text !== null };
}

export type AppOptions = {
	readonly agent: Agent;
	readonly site: Site;
	readonly stylesheet: string;
};

/**
 * The pages a customer sees. Each act is a call on the agent, as in the test interface. Connect is the one act with a
 * call of its own, `connectAnew`, which first reads again a permission the person's agent seems to have forgotten;
 * the test interface's `connect` never drops anything.
 */
export function appSurface({ agent, site, stylesheet }: AppOptions): Surface {
	const routes: readonly Route[] = [
		{ method: 'GET', path: '/', run: async () => page(lunchPage(site, MENU, lunchPageOf(await agent.view()))) },
		{
			method: 'GET',
			path: '/settings',
			run: async (request) => {
				const { notice, extra } = takeNotice(request);
				const state = settingsPageOf(await agent.view());
				return page(settingsPage(site, state, noticeShownOn(notice, state)), extra);
			},
		},
		{
			method: 'POST',
			path: '/settings/connect',
			run: async () => {
				const outcome = await agent.connectAnew();
				if (outcome.outcome === 'started') return redirect(outcome.goTo, { 'set-cookie': sessionCookie(outcome.session) });
				return outcome.outcome === 'unreachable' ? redirectWithNotice('unreachable') : redirect('/settings');
			},
		},
		{
			method: 'GET',
			path: '/settings/return',
			run: async (request) => {
				const outcome = await agent.handleReturn(sessionsIn(request.headers.cookie), request.query);
				return outcome.outcome === 'not-shared' || outcome.outcome === 'refused' ? redirectWithNotice(outcome.outcome) : redirect('/settings');
			},
		},
		{
			method: 'POST',
			path: '/settings/check',
			run: async () => {
				const outcome = await agent.sync();
				return outcome.outcome === 'unreachable' ? redirectWithNotice('check-unreachable') : redirect('/settings');
			},
		},
		{
			method: 'GET',
			path: '/bento.css',
			run: async () => ({ status: 200, type: 'text/css; charset=utf-8', headers: SECURITY, body: stylesheet }),
		},
	];
	return { routes, errors: appErrors(site) };
}
