import assert from 'node:assert/strict';
import { afterEach, describe, test } from 'node:test';
import { app } from '../support/app.ts';
import type { App, AppOptions } from '../support/app.ts';
import { refusalOf } from '../src/server.ts';
import type { Request } from '../src/server.ts';
import { asReference as moved, DEMO, reference } from '../support/reference.ts';
import { FIRST_TEXT } from '../support/world.ts';

let a: App;

async function start(options: AppOptions = {}): Promise<void> {
	await a?.cleanup();
	a = await app(options);
}

afterEach(() => a?.cleanup());

const asReference = (text: string, handle?: string): string => moved(a, text, handle);

/** The personal agent was started again with empty data: each of the next `times` reads of a permission it held is answered 404. */
function forget(times: number): void {
	for (let i = 0; i < times; i += 1) a.stub.fault('read', { kind: 'status', status: 404 });
}

/**
 * The request Chrome 158 sent for a click on a button of the settings page, header for header (REVIEW-4, finding 1).
 * The page asks for no referrer, so the browser says `Origin: null` also to its own origin, and says where the post
 * came from in `Sec-Fetch-Site`. Only the host and the target change.
 */
function browserPost(host: string): Record<string, string> {
	return {
		'content-type': 'application/x-www-form-urlencoded',
		origin: 'null',
		host,
		'sec-fetch-dest': 'document',
		'sec-fetch-mode': 'navigate',
		'sec-fetch-site': 'same-origin',
		'sec-fetch-user': '?1',
		'content-length': '0',
	};
}

describe('finding 1: Bento acts on the post its own button makes in a browser', () => {
	test('Personalize lunches with my agent: the post a browser sent is acted on', async () => {
		a = await app();
		const reply = await a.raw('POST', '/settings/connect', browserPost(new URL(a.base).host));
		assert.equal(reply.status, 303);
		assert.equal(reply.headers.get('location'), `${a.stub.origin}/openangel/connect/${a.stub.handles[0]}`);
		assert.match(reply.headers.get('set-cookie') ?? '', /^bento_session=/);
		assert.equal(a.stub.handles.length, 1);
	});

	test('Check now: the post a browser sent is acted on', async () => {
		a = await app();
		await a.connected();
		const seen = a.stub.seen.length;
		const reply = await a.raw('POST', '/settings/check', browserPost(new URL(a.base).host));
		assert.equal(reply.status, 303);
		assert.equal(reply.headers.get('location'), '/settings');
		assert.equal(a.stub.seen.length, seen + 1, 'the read was sent');
	});

	test('Sec-Fetch-Site decides alone: same-origin is acted on whatever Origin says, and any other value is refused whatever Origin says', async () => {
		a = await app();
		const host = new URL(a.base).host;
		for (const origin of ['null', 'https://evil.example', a.base, '']) {
			const own = await a.raw('POST', '/sync', { host, 'sec-fetch-site': 'same-origin', origin });
			assert.equal(own.text, '{"outcome":"not-connected"}', JSON.stringify(origin));
			for (const site of ['cross-site', 'same-site', 'none', '']) {
				assert.equal((await a.raw('POST', '/sync', { host, 'sec-fetch-site': site, origin })).status, 403, `${site} ${origin}`);
			}
		}
		assert.equal(a.stub.seen.length, 0);
	});

	test('with no Sec-Fetch-Site, Origin decides: none is acted on, null and a foreign one are refused', async () => {
		a = await app();
		const host = new URL(a.base).host;
		assert.equal((await a.raw('POST', '/sync', { host })).status, 200);
		assert.equal((await a.raw('POST', '/sync', { host, origin: a.base })).status, 200);
		for (const origin of ['null', 'https://evil.example']) assert.equal((await a.raw('POST', '/sync', { host, origin })).status, 403, origin);
	});
});

describe('finding 2: one 404 is not enough to forget a permission', () => {
	/** A text that ran out while the sharing stands, and a Check now that was answered 404: the page is settings-gone. */
	async function goneAfterOne404(): Promise<string> {
		await start(DEMO);
		const { permission } = await a.connected();
		a.clock.advance(61_000);
		forget(1);
		await a.post('/settings/check');
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-gone'));
		return permission;
	}

	test('the button reads once more, and when that read gives the answer again nothing is dropped and the page shows it', async () => {
		await goneAfterOne404();
		const state = a.stateFile();
		const handles = a.stub.handles.length;
		const pressed = await a.post('/settings/connect');
		assert.equal(pressed.status, 303);
		assert.equal(pressed.headers.get('location'), '/settings');
		assert.equal(pressed.headers.get('set-cookie'), null);
		assert.equal(a.stub.handles.length, handles, 'no new request was made');
		assert.equal(a.stateFile()?.includes(FIRST_TEXT), true, 'the text is held again');
		assert.notEqual(a.stateFile(), state);
		assert.equal(JSON.parse((await a.get('/personalization')).text).attempt, 'none');
		const page = (await a.get('/settings')).text;
		assert.equal(page.includes(`<blockquote class="held">${FIRST_TEXT}</blockquote>`), true);
		assert.equal(page.includes('Check now'), true);
		assert.equal(page.includes('/settings/connect'), false);
	});

	test('the button reads once more, and when that read gets no usable response nothing is dropped', async () => {
		await goneAfterOne404();
		const state = a.stateFile();
		a.stub.fault('read', { kind: 'status', status: 500 });
		const pressed = await a.post('/settings/connect');
		assert.equal(pressed.headers.get('location'), '/settings');
		assert.equal(a.stateFile(), state);
		assert.equal(JSON.parse((await a.get('/personalization')).text).attempt, 'none');
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-ran-out'));
	});

	test('the button reads once more, and when that read says the permission was revoked the page says so and no attempt starts', async () => {
		const permission = await goneAfterOne404();
		a.stub.revoke(permission);
		const pressed = await a.post('/settings/connect');
		assert.equal(pressed.headers.get('location'), '/settings');
		assert.equal(JSON.parse((await a.get('/personalization')).text).attempt, 'none');
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-revoked'));
	});

	test('the button drops the permission only when that read is answered 404 too, and then a new attempt starts', async () => {
		await goneAfterOne404();
		forget(1);
		const before = a.stub.seen.length;
		const pressed = await a.post('/settings/connect');
		assert.equal(pressed.status, 303);
		assert.match(pressed.headers.get('location') ?? '', new RegExp(`^${a.stub.origin}/openangel/connect/`));
		assert.equal(a.stub.seen.length >= before + 2, true, 'the read, and the request');
		assert.equal(a.stateFile(), null);
		assert.equal(JSON.parse((await a.get('/personalization')).text).attempt, 'open');
	});

	test('a page that is not settings-gone has no read made for it: the button acts as before', async () => {
		await start(DEMO);
		await a.connected();
		const seen = a.stub.seen.length;
		const pressed = await a.post('/settings/connect');
		assert.equal(pressed.headers.get('location'), '/settings');
		assert.equal(a.stub.seen.length, seen);
	});
});

describe('finding 3: a browser leaves port 80 out of Host and out of Origin', () => {
	const get = (host: string | undefined): Request => ({ method: 'GET', path: '/', query: '', headers: host === undefined ? {} : { host } });
	const post = (host: string, headers: Record<string, string> = {}): Request => ({ method: 'POST', path: '/settings/check', query: '', headers: { host, ...headers } });

	test('on port 80 the host without a port is Bento’s own, and so is the host as given', () => {
		for (const name of ['127.0.0.1', '[::1]']) {
			const own = { name, port: 80 };
			assert.equal(refusalOf(get(name), own), null, name);
			assert.equal(refusalOf(get(`${name}:80`), own), null, `${name}:80`);
			assert.equal(refusalOf(get(`${name}:81`), own), 'wrong-address');
			assert.equal(refusalOf(get('localhost'), own), 'wrong-address');
			assert.equal(refusalOf(get(undefined), own), 'wrong-address');
		}
	});

	test('on port 80 a post from a browser, with Sec-Fetch-Site or only with an Origin, is acted on, and a foreign one is not', () => {
		const own = { name: '127.0.0.1', port: 80 };
		assert.equal(refusalOf(post('127.0.0.1', { 'sec-fetch-site': 'same-origin', origin: 'null' }), own), null);
		assert.equal(refusalOf(post('127.0.0.1', { origin: 'http://127.0.0.1' }), own), null);
		assert.equal(refusalOf(post('127.0.0.1:80', { origin: 'http://127.0.0.1:80' }), own), null);
		assert.equal(refusalOf(post('127.0.0.1'), own), null);
		for (const origin of ['null', 'http://127.0.0.1:81', 'https://127.0.0.1', 'http://evil.example']) {
			assert.equal(refusalOf(post('127.0.0.1', { origin }), own), 'from-elsewhere', origin);
		}
		assert.equal(refusalOf(post('127.0.0.1', { 'sec-fetch-site': 'cross-site' }), own), 'from-elsewhere');
	});

	test('on any other port nothing changes: the port is part of the host and of the origin', () => {
		const own = { name: '127.0.0.1', port: 4310 };
		assert.equal(refusalOf(get('127.0.0.1:4310'), own), null);
		assert.equal(refusalOf(get('127.0.0.1'), own), 'wrong-address');
		assert.equal(refusalOf(post('127.0.0.1:4310', { origin: 'http://127.0.0.1:4310' }), own), null);
		assert.equal(refusalOf(post('127.0.0.1:4310', { origin: 'http://127.0.0.1' }), own), 'from-elsewhere');
	});
});
