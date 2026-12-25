import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { dirname } from 'node:path';
import { rmSync, writeFileSync } from 'node:fs';
import { afterEach, describe, test } from 'node:test';
import { parseConfig } from '../src/config.ts';
import { app } from '../support/app.ts';
import type { App, AppOptions } from '../support/app.ts';
import { asReference as moved, DEMO, reference } from '../support/reference.ts';
import { MAIN } from '../support/service.ts';
import { FIRST_TEXT } from '../support/world.ts';

let a: App;

async function start(options: AppOptions = {}): Promise<void> {
	await a?.cleanup();
	a = await app(options);
}

afterEach(() => a?.cleanup());

const asReference = (text: string, handle?: string): string => moved(a, text, handle);

const FOREIGN = ['cross-site', 'same-site', 'none', '', 'Same-Origin', 'same-origin, cross-site'];

describe('finding 1: a post to the test interface comes from where it says', () => {
	test('POST /connect from another site changes nothing: the attempt under way stays, and nothing is sent', async () => {
		await start();
		await a.post('/settings/connect');
		const handle = a.stub.handles.at(-1);
		const seen = a.stub.seen.length;
		for (const site of FOREIGN) {
			const reply = await a.post('/connect', { 'sec-fetch-site': site });
			assert.equal(reply.status, 403, JSON.stringify(site));
			assert.equal(reply.headers.get('cache-control'), 'no-store');
		}
		assert.equal(a.stub.seen.length, seen);
		assert.equal(a.stub.handles.at(-1), handle);
		assert.equal(JSON.parse((await a.get('/personalization')).text).attempt, 'open');
	});

	test('POST /sync from another site changes nothing and sends nothing', async () => {
		await start();
		await a.connected();
		const seen = a.stub.seen.length;
		for (const site of FOREIGN) {
			const reply = await a.post('/sync', { 'sec-fetch-site': site });
			assert.equal(reply.status, 403, JSON.stringify(site));
		}
		assert.equal(a.stub.seen.length, seen);
	});

	test('a post that says same-origin, or says nothing, is answered as before', async () => {
		await start();
		const bare: Record<string, string> = {};
		for (const headers of [bare, { 'sec-fetch-site': 'same-origin' }]) {
			const reply = await a.post('/sync', headers);
			assert.equal(reply.status, 200);
			assert.equal(reply.text, '{"outcome":"not-connected"}');
		}
		assert.equal((await a.post('/connect')).text.startsWith('{"outcome":"started"'), true);
		assert.equal((await a.get('/return?request=x', { 'sec-fetch-site': 'cross-site' })).status, 200);
	});
});

describe('finding 2: a text that ran out while the sharing stands', () => {
	test('the page is settings-ran-out, with Check now, and Check now brings the text back', async () => {
		await start(DEMO);
		await a.connected();
		a.clock.advance(61_000);
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-ran-out'));
		assert.equal(asReference((await a.get('/')).text), reference('lunch-plain'));
		await a.post('/settings/check');
		assert.equal((await a.get('/settings')).text.includes('Personalized with your agent'), true);
	});

	test('the page is settings-expired only when the sharing itself ended', async () => {
		await start({ env: { OA_LASTS_SECONDS: '60' } });
		await a.connected('shareOnce');
		a.clock.advance(120_000);
		await a.post('/settings/check');
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-expired'));
	});
});

describe('finding 3: a trailing slash in OA_PERSONAL_AGENT_URL', () => {
	const env = {
		OA_CLIENT_ID: 'bento',
		OA_CLIENT_SECRET: 's',
		OA_ACCOUNT: 'ana@mail.example',
		OA_LASTS_SECONDS: '60',
		OA_STOP_WITHIN_SECONDS: '60',
		OA_LISTEN_ADDR: '127.0.0.1:0',
		OA_STATE_PATH: '/tmp/never-used.json',
	};

	test('is a configuration error that says why', () => {
		for (const url of ['http://127.0.0.1:8787/', 'https://agent.example/', 'ftp://x/']) {
			const parsed = parseConfig({ ...env, OA_PERSONAL_AGENT_URL: url });
			assert.equal(parsed.ok, false, url);
			assert.match(parsed.ok ? '' : parsed.error, /OA_PERSONAL_AGENT_URL.*trailing slash/, url);
		}
		assert.equal(parseConfig({ ...env, OA_PERSONAL_AGENT_URL: 'http://127.0.0.1:8787' }).ok, true);
	});

	test('stops the service at start-up with the message', () => {
		const result = spawnSync('node', [MAIN], {
			env: { PATH: process.env['PATH'] ?? '', ...env, OA_PERSONAL_AGENT_URL: 'http://127.0.0.1:8787/' },
			encoding: 'utf8',
			timeout: 5000,
		});
		assert.equal(result.status, 2);
		assert.match(result.stderr, /configuration error: OA_PERSONAL_AGENT_URL.*trailing slash/);
	});
});

describe('finding 4: every answer of the app carries the four headers, and an error is a page', () => {
	const FOUR = ['content-security-policy', 'x-content-type-options', 'referrer-policy', 'cache-control'];

	test('404 and 405 are pages in the look of the app with the four headers', async () => {
		await start();
		const missing = await a.get('/favicon.ico');
		const wrong = await a.post('/');
		assert.equal(missing.status, 404);
		assert.equal(wrong.status, 405);
		assert.equal(wrong.headers.get('allow'), 'GET');
		assert.equal(missing.text, reference('error-not-found'));
		assert.equal(wrong.text, reference('error-not-allowed'));
		for (const reply of [missing, wrong]) {
			for (const name of FOUR) assert.notEqual(reply.headers.get(name), null, `${reply.status} ${name}`);
			assert.match(reply.headers.get('content-type') ?? '', /^text\/html; charset=utf-8$/);
			assert.match(reply.text, /<link rel="stylesheet" href="bento.css">/);
			assert.equal(reply.text.includes('{'), false);
		}
	});

	test('a save that fails shows a page, with the four headers, and not JSON', async () => {
		await start();
		await a.connected();
		rmSync(dirname(a.statePath), { recursive: true, force: true });
		writeFileSync(dirname(a.statePath), 'in the way');
		const failed = await a.post('/settings/check');
		assert.equal(failed.status, 500);
		assert.equal(failed.text, reference('error-failed'));
		for (const name of FOUR) assert.notEqual(failed.headers.get(name), null, name);
		assert.match(failed.headers.get('content-type') ?? '', /^text\/html/);
		assert.match(failed.text, /<link rel="stylesheet" href="bento.css">/);
		assert.equal(failed.text.includes('"error"'), false);
	});

	test('the test interface answers an error as it did, in JSON', async () => {
		await start();
		const wrong = await a.get('/sync');
		assert.equal(wrong.status, 405);
		assert.equal(wrong.headers.get('content-type'), 'application/json');
		assert.equal(wrong.text, '{"error":"method not allowed"}');
	});
});

describe('finding 5: a notice is shown once, after the act that caused it', () => {
	test('no address brings one up', async () => {
		await start();
		for (const word of ['refused', 'not-shared', 'unreachable']) {
			assert.equal(asReference((await a.get(`/settings?said=${word}`)).text), reference('settings-none'), word);
		}
	});

	test('each notice is shown right after its act, and a reload does not show it again', async () => {
		await start();
		const declined = await a.approve();
		const back = await a.get(`/settings/return?${a.stub.decline(declined.handle)}`);
		assert.equal(back.headers.get('location'), '/settings');
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-not-shared'));
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-none'));

		const unknown = await a.approve();
		const refused = await a.get(`/settings/return?${a.stub.back(unknown.handle, 'p_unknown')}`);
		assert.equal(refused.headers.get('location'), '/settings');
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-refused'));
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-none'));

		a.stub.fault('request', { kind: 'status', status: 500 });
		const unreachable = await a.post('/settings/connect');
		assert.equal(unreachable.headers.get('location'), '/settings');
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-unreachable'));
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-none'));
	});

	test('a cookie that holds anything but a word of the list shows nothing, and is cleared', async () => {
		await start();
		const page = await a.get('/settings', { cookie: 'bento_notice=<b>x</b>' });
		assert.equal(asReference(page.text), reference('settings-none'));
		assert.match(page.headers.get('set-cookie') ?? '', /^bento_notice=; .*Max-Age=0/);
	});
});

describe('finding 7: the cookie has a name of its own', () => {
	test('the session cookie is bento_session, and a session under another name is not one', async () => {
		await start();
		const started = await a.post('/settings/connect');
		const cookie = started.headers.get('set-cookie') ?? '';
		assert.match(cookie, /^bento_session=[A-Za-z0-9_-]+; Path=\/; HttpOnly; SameSite=Lax$/);
		const value = cookie.split(';')[0]?.split('=')[1] ?? '';
		const handle = a.stub.handles.at(-1) ?? '';
		const { query } = a.stub.approve(handle, { mode: 'keepCurrent', text: FIRST_TEXT });
		await a.get(`/settings/return?${query}`, { cookie: `oa_session=${value}` });
		assert.equal(a.stub.count('read'), 0);
		await a.get(`/settings/return?${query}`, { cookie: `other=1; bento_session=${value}` });
		assert.equal(a.stub.count('read'), 1);
	});
});
