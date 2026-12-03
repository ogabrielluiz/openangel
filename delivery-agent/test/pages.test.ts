import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { ASKING } from '../src/asking.ts';
import { MENU, TODAYS_PICK } from '../src/menu.ts';
import { escapeHtml, html, join as joined } from '../src/html.ts';
import { formatLocal, lunchPage, noticeFor, NOTICES, settingsPage } from '../src/pages.ts';
import type { LunchPage, Notice, SettingsPage, Site } from '../src/pages.ts';
import { pickDish } from '../src/pick.ts';

const REFERENCE = join(import.meta.dirname, '..', '..', 'app-reference');
const reference = (name: string): string => readFileSync(join(REFERENCE, `${name}.html`), 'utf8');

const AGENT = 'http://127.0.0.1:8787';
const SITE: Site = { account: 'ana@mail.example', ...ASKING, agentUrl: AGENT };
const GO_TO = `${AGENT}/openangel/connect/r_Jm4tQ9wZc2Hx`;
const TEXT_ONE = 'I like Thai curries and noodle soups for lunch.';
const TEXT_TWO = 'These days I prefer soups and sandwiches for weekday lunches.';
// 2026-12-10T12:06:00Z seen from UTC, written in the time zone of whoever runs the test.
const USE_BY = new Date(2026, 11, 10, 12, 6, 0).getTime();

function lunch(text: string | null): LunchPage {
	return { pick: pickDish(MENU, TODAYS_PICK, text), holdsText: text !== null };
}

const lunchStates: [string, LunchPage][] = [
	['lunch', lunch(TEXT_ONE)],
	['lunch-second', lunch(TEXT_TWO)],
	['lunch-plain', lunch(null)],
	['lunch-no-match', lunch('Nothing on this menu.')],
];

const settingsStates: [string, SettingsPage, Notice | null][] = [
	['settings-none', { kind: 'none' }, null],
	['settings-waiting', { kind: 'waiting', goTo: GO_TO }, null],
	['settings-finishing', { kind: 'finishing' }, null],
	['settings-active', { kind: 'active', text: TEXT_ONE, version: 1, useBy: USE_BY }, null],
	['settings-unanswered', { kind: 'unanswered', text: TEXT_ONE, version: 1, useBy: USE_BY }, null],
	['settings-long', { kind: 'active', text: `${'m'.repeat(400)} I avoid ${'x'.repeat(200)}.`, version: 12, useBy: USE_BY }, null],
	[
		'settings-markup',
		{ kind: 'active', text: 'I like <i>curry</i> & "soup". <script>alert(1)</script>', version: 2, useBy: USE_BY },
		null,
	],
	['settings-cleared', { kind: 'cleared' }, null],
	['settings-revoked', { kind: 'revoked' }, null],
	['settings-ran-out', { kind: 'ran-out' }, null],
	['settings-expired', { kind: 'expired' }, null],
	['settings-not-shared', { kind: 'none' }, 'not-shared'],
	['settings-unreachable', { kind: 'none' }, 'unreachable'],
	['settings-refused', { kind: 'none' }, 'refused'],
	['settings-gone', { kind: 'gone' }, null],
	['settings-ran-out-unreachable', { kind: 'ran-out' }, 'check-unreachable'],
	['settings-cleared-unreachable', { kind: 'cleared' }, 'check-unreachable'],
];

for (const [name, state] of lunchStates) {
	test(`the page built from the state of ${name} is the reference page, byte for byte`, () => {
		assert.equal(lunchPage(SITE, MENU, state), reference(name));
	});
}

for (const [name, state, notice] of settingsStates) {
	test(`the page built from the state of ${name} is the reference page, byte for byte`, () => {
		assert.equal(settingsPage(SITE, state, notice), reference(name));
	});
}

test('the question and the purpose Bento asks with are the ones the reference shows', () => {
	assert.ok(reference('settings-none').includes(`<p class="quote">${ASKING.question}</p>`));
	assert.ok(reference('settings-none').includes(`<p>${ASKING.purpose}</p>`));
});

test('a text that holds markup is escaped, and no page holds a script', () => {
	const page = settingsPage(SITE, { kind: 'active', text: '<img src=x onerror=alert(1)> \' "', version: 1, useBy: USE_BY }, null);
	assert.ok(page.includes('&lt;img src=x onerror=alert(1)&gt; &#x27; &quot;'));
	assert.equal(page.includes('<img'), false);
	for (const [, state] of lunchStates) assert.equal(lunchPage(SITE, MENU, state).includes('<script'), false);
	for (const [, state, notice] of settingsStates) {
		assert.equal(settingsPage(SITE, state, notice).replace(/&lt;script&gt;.*&lt;\/script&gt;/, '').includes('<script'), false);
	}
});

test('every value that is data is escaped, in whatever place it appears', () => {
	const hostile = '"><b id="x">&\'';
	const site: Site = { account: hostile, question: hostile, purpose: hostile, agentUrl: hostile };
	const goTo = hostile;
	const dish = { name: hostile, what: hostile, price: hostile, words: ['rice'] };
	const pages = [
		settingsPage(site, { kind: 'waiting', goTo }, null),
		settingsPage(site, { kind: 'active', text: hostile, version: 1, useBy: USE_BY }, null),
		settingsPage(site, { kind: 'cleared' }, null),
		lunchPage(site, [dish], { pick: { dish, matched: [hostile] }, holdsText: true }),
		lunchPage(site, [dish], { pick: { dish, matched: [] }, holdsText: true }),
	];
	for (const page of pages) {
		assert.equal(page.includes('<b id'), false);
		assert.equal(page.includes(hostile), false);
		assert.ok(page.includes(escapeHtml(hostile)));
	}
	assert.equal(escapeHtml(hostile), '&quot;&gt;&lt;b id=&quot;x&quot;&gt;&amp;&#x27;');
});

test('a notice comes from a fixed list, chosen by a word, and the word is never shown', () => {
	for (const word of ['not-shared', 'refused', 'unreachable', 'check-unreachable'] as const) assert.equal(noticeFor(word), word);
	for (const word of [null, '', 'x', '<b>', 'toString', '__proto__', 'constructor', 'Refused', 'refused ']) {
		assert.equal(noticeFor(word), null, String(word));
	}
	const page = settingsPage(SITE, { kind: 'none' }, noticeFor('refused'));
	assert.ok(page.includes(NOTICES.refused));
	assert.equal(page.includes('>refused<'), false);
});

test('a page without an address for the agent has no link to it', () => {
	const page = settingsPage({ ...SITE, agentUrl: null }, { kind: 'cleared' }, null);
	assert.ok(page.includes('To change or stop what you share, open your agent. Bento cannot'));
	assert.equal(page.includes('<a href="http'), false);
});

test('a time is written as Thu 10 Dec, 12:06 in the time zone of the process', () => {
	assert.equal(formatLocal(USE_BY), 'Thu 10 Dec, 12:06');
	assert.equal(formatLocal(new Date(2026, 0, 5, 9, 4, 59, 999).getTime()), 'Mon 5 Jan, 09:04');
	const probe = join(import.meta.dirname, '..', 'src', 'pages.ts');
	const script = `import { formatLocal } from ${JSON.stringify(probe)}; process.stdout.write(formatLocal(Date.parse('2026-12-10T12:06:00Z')));`;
	const seen = (zone: string): string =>
		spawnSync('node', ['--input-type=module', '-e', script], { env: { PATH: process.env['PATH'] ?? '', TZ: zone }, encoding: 'utf8' }).stdout;
	assert.equal(seen('UTC'), 'Thu 10 Dec, 12:06');
	assert.equal(seen('America/Sao_Paulo'), 'Thu 10 Dec, 09:06');
	assert.equal(seen('Asia/Tokyo'), 'Thu 10 Dec, 21:06');
	assert.equal(seen('Pacific/Kiritimati'), 'Fri 11 Dec, 02:06');
});

test('whatever is put into a page is escaped unless it is already markup', () => {
	const hostile = '<img src=x onerror=alert(1)>';
	assert.equal(html`<p>${hostile}</p>`.text, '<p>&lt;img src=x onerror=alert(1)&gt;</p>');
	assert.equal(html`<p>${7}</p>`.text, '<p>7</p>');
	assert.equal(html`<p>${html`<b>${hostile}</b>`}</p>`.text, '<p><b>&lt;img src=x onerror=alert(1)&gt;</b></p>');
	assert.equal(joined([html`<i>${'a&b'}</i>`, html`<i>c</i>`], html`\n`).text, '<i>a&amp;b</i>\n<i>c</i>');
	// Markup has to be said with the template. A string that looks like markup is only a string.
	assert.equal(html`${'<b>x</b>'}`.text, '&lt;b&gt;x&lt;/b&gt;');
});

test('markup cannot be made from data outside html.ts: tsc refuses it, and nothing at run time takes it for markup', () => {
	const lookalike = { text: '<b>x</b>' };
	// @ts-expect-error an object that has a text of its own is not markup
	const shown = html`${lookalike}`;
	assert.equal(shown.text, '[object Object]');
	// @ts-expect-error a separator is markup, and a string is not
	const never = (): unknown => joined([html`a`, html`b`], '<hr>');
	assert.equal(typeof never, 'function');
});
