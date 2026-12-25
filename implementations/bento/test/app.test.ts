import assert from 'node:assert/strict';
import { afterEach, describe, test } from 'node:test';
import { app } from '../support/app.ts';
import type { App, AppOptions } from '../support/app.ts';
import { asReference as moved, DEMO, reference } from '../support/reference.ts';
import { FIRST_TEXT } from '../support/world.ts';

let a: App;

async function start(options: AppOptions = {}): Promise<void> {
	await a?.cleanup();
	a = await app(options);
}

afterEach(() => a?.cleanup());

const asReference = (text: string, handle?: string): string => moved(a, text, handle);

const HEADERS = {
	'content-security-policy': "default-src 'none'; style-src 'self'; base-uri 'none'; frame-ancestors 'none'",
	'x-content-type-options': 'nosniff',
	'referrer-policy': 'no-referrer',
	'cache-control': 'no-store',
};

describe('the pages', () => {
	test('GET /, /settings and /bento.css answer 200, and the stylesheet is the reference stylesheet', async () => {
		await start();
		for (const path of ['/', '/settings', '/bento.css']) assert.equal((await a.get(path)).status, 200, path);
		const css = await a.get('/bento.css');
		assert.equal(css.text, reference('bento', 'css'));
		assert.match(css.headers.get('content-type') ?? '', /^text\/css/);
	});

	test('every page and redirect carries the four headers', async () => {
		await start();
		const replies = [
			await a.get('/'),
			await a.get('/settings'),
			await a.get('/settings', { cookie: 'bento_notice=refused' }),
			await a.get('/bento.css'),
			await a.get('/settings/return?request=r_x'),
			await a.post('/settings/check'),
			await a.post('/settings/connect', { 'sec-fetch-site': 'cross-site' }),
		];
		for (const reply of replies) {
			for (const [name, value] of Object.entries(HEADERS)) assert.equal(reply.headers.get(name), value, `${reply.status} ${name}`);
		}
		assert.match((await a.get('/')).headers.get('content-type') ?? '', /^text\/html; charset=utf-8$/);
	});

	test('with nothing held the lunch page is lunch-plain and the settings page is settings-none', async () => {
		await start();
		assert.equal(asReference((await a.get('/')).text), reference('lunch-plain'));
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-none'));
	});

	test('a notice is chosen by a word in a cookie Bento set, from a fixed list, and the word is never shown', async () => {
		await start();
		const cases: [string, string][] = [
			['not-shared', 'settings-not-shared'],
			['refused', 'settings-refused'],
			['unreachable', 'settings-unreachable'],
		];
		for (const [word, page] of cases) {
			const shown = await a.get('/settings', { cookie: `bento_notice=${word}` });
			assert.equal(asReference(shown.text), reference(page), word);
			assert.match(shown.headers.get('set-cookie') ?? '', /^bento_notice=; Path=\/settings; Max-Age=0; HttpOnly; SameSite=Lax$/);
		}
		for (const word of ['<b>x</b>', 'nonsense', 'toString', '']) {
			const page = (await a.get('/settings', { cookie: `bento_notice=${word}` })).text;
			assert.equal(asReference(page), reference('settings-none'), word);
		}
		assert.equal((await a.get('/settings')).headers.get('set-cookie'), null);
	});

	test('other paths and methods are refused', async () => {
		await start();
		assert.equal((await a.get('/nowhere')).status, 404);
		const wrong = await a.get('/settings/connect');
		assert.equal(wrong.status, 405);
		assert.equal(wrong.headers.get('allow'), 'POST');
		assert.equal((await a.post('/')).status, 405);
	});
});

describe('connecting through the app', () => {
	test('POST /settings/connect sends the browser to the personal agent with the cookie, and the page waits there', async () => {
		await start();
		const started = await a.post('/settings/connect');
		const handle = a.stub.handles[0] ?? '';
		assert.equal(started.status, 303);
		assert.equal(started.headers.get('location'), `${a.stub.origin}/openangel/connect/${handle}`);
		const cookie = started.headers.get('set-cookie') ?? '';
		assert.match(cookie, /^bento_session=[A-Za-z0-9_-]+; Path=\/; HttpOnly; SameSite=Lax$/);
		assert.equal(asReference((await a.get('/settings')).text, handle), reference('settings-waiting'));
	});

	test('the return shows settings-active with the text the stub gave, and the lunch page follows it', async () => {
		await start(DEMO);
		const { returnPath, handle } = await a.approve('keepCurrent', FIRST_TEXT);
		const back = await a.get(returnPath);
		assert.equal(back.status, 303);
		assert.equal(back.headers.get('location'), '/settings');
		assert.equal(asReference((await a.get('/settings')).text, handle), reference('settings-active'));
		assert.equal(asReference((await a.get('/')).text), reference('lunch'));
		assert.equal(a.stub.count('read'), 1);
	});

	test('a return without the cookie changes nothing', async () => {
		await start();
		const { returnPath, handle } = await a.approve();
		for (const cookie of ['', 'bento_session=forged']) {
			const back = await a.get(returnPath, { cookie });
			assert.equal(back.headers.get('location'), '/settings');
		}
		assert.equal(a.stub.count('read'), 0);
		assert.equal(asReference((await a.get('/settings')).text, handle), reference('settings-waiting'));
		assert.equal(a.stateFile(), null);
	});

	test('a text that holds markup arrives on the page as typed', async () => {
		await start(DEMO);
		const typed = 'I like <i>curry</i> & "soup". <script>alert(1)</script>';
		const { permission } = await a.connected('keepCurrent', FIRST_TEXT);
		a.stub.revise(permission, typed);
		await a.post('/settings/check');
		const page = (await a.get('/settings')).text;
		assert.equal(asReference(page), reference('settings-markup'));
		assert.equal(page.includes('<script'), false);
		assert.equal(page.includes('<i>'), false);
	});

	test('the second text gives lunch-second, and a text with no dish word gives lunch-no-match', async () => {
		await start(DEMO);
		const { permission } = await a.connected();
		a.stub.revise(permission, 'These days I prefer soups and sandwiches for weekday lunches.');
		await a.post('/settings/check');
		assert.equal(asReference((await a.get('/')).text), reference('lunch-second'));
		a.stub.revise(permission, 'Nothing from this menu.');
		await a.post('/settings/check');
		assert.equal(asReference((await a.get('/')).text), reference('lunch-no-match'));
	});

	test('the return sets the not-shared and refused notices, and any other outcome sets none', async () => {
		await start();
		const first = await a.approve();
		const declined = await a.get(`/settings/return?${a.stub.decline(first.handle)}`);
		assert.equal(declined.headers.get('location'), '/settings');
		assert.match(declined.headers.get('set-cookie') ?? '', /^bento_notice=not-shared; Path=\/settings; Max-Age=120; HttpOnly; SameSite=Lax$/);
		const second = await a.approve();
		const refused = await a.get(`/settings/return?${a.stub.back(second.handle, 'p_unknown')}`);
		assert.equal(refused.headers.get('location'), '/settings');
		assert.match(refused.headers.get('set-cookie') ?? '', /^bento_notice=refused;/);
		const third = await a.approve();
		a.stub.fault('read', { kind: 'status', status: 503 });
		for (const path of [third.returnPath, third.returnPath, `/settings/return?${a.stub.decline('nothing')}`]) {
			const reply = await a.get(path);
			assert.equal(reply.headers.get('location'), '/settings');
			assert.equal(reply.headers.get('set-cookie'), null);
		}
	});

	test('a start that gets no usable response says so once, and a connected one goes to the settings page with no notice', async () => {
		await start();
		a.stub.fault('request', { kind: 'status', status: 500 });
		const failed = await a.post('/settings/connect');
		assert.equal(failed.headers.get('location'), '/settings');
		assert.match(failed.headers.get('set-cookie') ?? '', /^bento_notice=unreachable;/);
		await a.connected();
		const before = a.stub.seen.length;
		const already = await a.post('/settings/connect');
		assert.equal(already.headers.get('location'), '/settings');
		assert.equal(already.headers.get('set-cookie'), null);
		assert.equal(a.stub.seen.length, before);
	});
});

describe('the page of each state', () => {
	test('finishing: the person answered and the first read is still waiting, whatever an older permission was', async () => {
		await start();
		const old = await a.connected();
		a.stub.revoke(old.permission);
		await a.post('/settings/check');
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-revoked'));
		const { returnPath, handle } = await a.approve();
		assert.equal(asReference((await a.get('/settings')).text, handle), reference('settings-waiting'));
		a.stub.fault('read', { kind: 'status', status: 503 });
		await a.get(returnPath);
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-finishing'));
	});

	test('unanswered: the last read gave no usable response and the text is still held', async () => {
		await start(DEMO);
		await a.connected();
		a.stub.fault('read', { kind: 'status', status: 500 });
		await a.post('/settings/check');
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-unanswered'));
		await a.post('/settings/check');
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-active'));
	});

	test('cleared, revoked and expired', async () => {
		await start();
		const { permission } = await a.connected();
		a.stub.setAside(permission);
		await a.post('/settings/check');
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-cleared'));
		assert.equal(asReference((await a.get('/')).text), reference('lunch-plain'));
		a.stub.revoke(permission);
		await a.post('/settings/check');
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-revoked'));
		await start({ env: { OA_LASTS_SECONDS: '60' } });
		await a.connected('shareOnce');
		a.clock.advance(120_000);
		await a.post('/settings/check');
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-expired'));
	});
});

describe('Bento’s own posts come from Bento’s own pages', () => {
	test('a post whose Sec-Fetch-Site is present and is not same-origin changes nothing and is answered 403', async () => {
		await start();
		await a.connected();
		const seen = a.stub.seen.length;
		for (const site of ['cross-site', 'same-site', 'none', '', 'Same-Origin', 'same-origin, cross-site']) {
			for (const path of ['/settings/connect', '/settings/check']) {
				const reply = await a.post(path, { 'sec-fetch-site': site });
				assert.equal(reply.status, 403, `${path} ${site}`);
				assert.equal(reply.text, reference('error-not-accepted'));
				assert.equal(reply.headers.get('location'), null);
			}
		}
		assert.equal(a.stub.seen.length, seen);
	});

	test('a post that says same-origin, or says nothing, is acted on', async () => {
		await start();
		assert.equal((await a.post('/settings/connect', { 'sec-fetch-site': 'same-origin' })).status, 303);
		assert.equal((await a.post('/settings/connect')).status, 303);
		assert.equal((await a.post('/settings/check', { 'sec-fetch-site': 'same-origin' })).status, 303);
	});

	test('the return is a navigation from another site, and is not refused for that', async () => {
		await start();
		const { returnPath } = await a.approve();
		assert.equal((await a.get(returnPath, { 'sec-fetch-site': 'cross-site' })).status, 303);
	});
});
