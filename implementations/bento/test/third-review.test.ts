import assert from 'node:assert/strict';
import { afterEach, describe, test } from 'node:test';
import { app } from '../support/app.ts';
import type { App, AppOptions } from '../support/app.ts';
import { parseOrigin } from '../src/config.ts';
import { createHttpServer, json, listen } from '../src/server.ts';
import type { Surface } from '../src/server.ts';
import { asReference as moved, DEMO, reference } from '../support/reference.ts';
import { FIRST_TEXT } from '../support/world.ts';

let a: App;

async function start(options: AppOptions = {}): Promise<void> {
	await a?.cleanup();
	a = await app(options);
}

afterEach(() => a?.cleanup());

const asReference = (text: string, handle?: string): string => moved(a, text, handle);

const POSTS = ['/settings/connect', '/settings/check', '/connect', '/sync'];
const APP_ROUTES = ['/', '/settings', '/bento.css', '/settings/return?request=r_x', '/nowhere'];

describe('finding 1: a post from another site, in a browser that sends no Sec-Fetch-Site', () => {
	const ELSEWHERE = ['https://evil.example', 'null', 'http://127.0.0.1:1', 'http://localhost', ''];

	test('an Origin that is not Bento’s own is refused on every post, and nothing is done', async () => {
		await start();
		await a.connected();
		await a.post('/settings/connect');
		const seen = a.stub.seen.length;
		const state = a.stateFile();
		for (const path of POSTS) {
			for (const origin of ELSEWHERE) {
				const reply = await a.post(path, { origin });
				assert.equal(reply.status, 403, `${path} ${JSON.stringify(origin)}`);
				assert.equal(reply.headers.get('set-cookie'), null, path);
			}
		}
		assert.equal(a.stub.seen.length, seen);
		assert.equal(a.stateFile(), state);
	});

	test('an Origin that is Bento’s own, and no Origin at all, are acted on', async () => {
		await start();
		assert.equal((await a.post('/sync', { origin: a.base })).text, '{"outcome":"not-connected"}');
		assert.equal((await a.post('/sync')).text, '{"outcome":"not-connected"}');
		assert.equal((await a.post('/settings/check', { origin: a.base })).status, 303);
		assert.equal((await a.post('/settings/connect', { origin: a.base })).status, 303);
	});

	test('a post that says same-origin is acted on, whatever else it carries', async () => {
		await start();
		assert.equal((await a.post('/sync', { 'sec-fetch-site': 'same-origin', origin: a.base })).status, 200);
	});

	test('a get that carries another origin is not a post, and is answered', async () => {
		await start();
		assert.equal((await a.get('/settings', { origin: 'https://evil.example' })).status, 200);
	});
});

describe('finding 2: Bento answers at its own address and no other', () => {
	const hostsOtherThanOwn = (): string[] => {
		const port = new URL(a.base).port;
		return ['evil.example', `evil.example:${port}`, `localhost:${port}`, '127.0.0.1', `127.0.0.1:${Number(port) + 1}`, `[::1]:${port}`];
	};

	test('every route of the app answers a wrong host with 421 and error-wrong-address, and holds nothing back for it but a page', async () => {
		await start();
		await a.connected();
		const seen = a.stub.seen.length;
		for (const host of hostsOtherThanOwn()) {
			for (const path of APP_ROUTES) {
				const reply = await a.raw('GET', path, { host, cookie: 'bento_notice=refused' });
				assert.equal(reply.status, 421, `${host} ${path}`);
				assert.equal(reply.text, reference('error-wrong-address'), `${host} ${path}`);
				assert.equal(reply.text.includes(FIRST_TEXT), false);
				assert.equal(reply.text.includes('ana@mail.example'), false, `the account is on the page for ${host} ${path}`);
				assert.equal(reply.headers.get('set-cookie'), null, `${host} ${path}`);
				assert.equal(reply.headers.get('cache-control'), 'no-store');
				assert.notEqual(reply.headers.get('content-security-policy'), null);
			}
		}
		assert.equal(a.stub.seen.length, seen);
	});

	test('every route of the test interface answers a wrong host in JSON, and the text is not in it', async () => {
		await start();
		await a.connected();
		const seen = a.stub.seen.length;
		for (const host of hostsOtherThanOwn()) {
			for (const [method, path] of [['GET', '/personalization'], ['POST', '/connect'], ['GET', '/return?request=x'], ['POST', '/sync']] as const) {
				const reply = await a.raw(method, path, { host });
				assert.equal(reply.status, 421, `${host} ${method} ${path}`);
				assert.equal(reply.headers.get('content-type'), 'application/json');
				assert.equal(reply.text, '{"error":"wrong address"}');
				assert.equal(reply.headers.get('set-cookie'), null);
			}
		}
		assert.equal(a.stub.seen.length, seen);
		assert.equal(JSON.parse((await a.get('/personalization')).text).paragraph, FIRST_TEXT);
	});

	test('a refused post changes nothing: no attempt, no cookie, nothing sent', async () => {
		await start();
		const reply = await a.raw('POST', '/settings/connect', { host: 'evil.example' });
		assert.equal(reply.status, 421);
		assert.equal(reply.headers.get('set-cookie'), null);
		assert.equal(a.stub.seen.length, 0);
		assert.equal(JSON.parse((await a.get('/personalization')).text).attempt, 'none');
	});

	test('the address as given is answered, with a cookie and a path or without', async () => {
		await start();
		const host = new URL(a.base).host;
		assert.equal((await a.raw('GET', '/personalization', { host })).status, 200);
		assert.equal(asReference((await a.raw('GET', '/settings', { host })).text), reference('settings-none'));
	});
});

describe('finding 3: the rule for where a request may come from is not something a route remembers', () => {
	test('a post route that does nothing about it is still refused when the post comes from elsewhere', async () => {
		const ran: string[] = [];
		const errors = { notFound: () => json(404, {}), notAllowed: () => json(405, {}), failed: () => json(500, {}), fromElsewhere: () => json(403, { own: 'refusal' }), wrongAddress: () => json(421, { own: 'address' }) };
		const surface: Surface = {
			routes: [{ method: 'POST', path: '/new', run: async () => (ran.push('run'), json(200, {})) }],
			errors,
		};
		const server = createHttpServer({ surfaces: [], unmatched: surface, hostName: '127.0.0.1', log: () => undefined });
		const port = await listen(server, '127.0.0.1', 0);
		try {
			const call = async (headers: Record<string, string>, name = '127.0.0.1') => {
				const response = await fetch(`http://${name}:${port}/new`, { method: 'POST', headers });
				return { status: response.status, text: await response.text() };
			};
			assert.deepEqual(await call({ 'sec-fetch-site': 'cross-site' }), { status: 403, text: '{"own":"refusal"}' });
			assert.deepEqual(await call({ origin: 'https://evil.example' }), { status: 403, text: '{"own":"refusal"}' });
			assert.deepEqual(await call({}, 'localhost'), { status: 421, text: '{"own":"address"}' });
			assert.deepEqual(ran, []);
			assert.equal((await call({})).status, 200);
			assert.deepEqual(ran, ['run']);
		} finally {
			server.close();
			server.closeAllConnections();
		}
	});
});

/** The personal agent was started again with empty data: every read of a permission it held is answered 404. */
function forget(times = 6): void {
	for (let i = 0; i < times; i += 1) a.stub.fault('read', { kind: 'status', status: 404 });
}

describe('finding 4: an agent that no longer knows the connection', () => {
	test('with no text held, the page is settings-gone, whether the text was cleared or ran out', async () => {
		await start(DEMO);
		const { permission } = await a.connected();
		a.stub.setAside(permission);
		await a.post('/settings/check');
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-cleared'));
		forget();
		await a.post('/settings/check');
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-gone'));

		await start(DEMO);
		await a.connected();
		forget();
		await a.post('/settings/check');
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-unanswered'));
		a.clock.advance(61_000);
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-gone'));
		assert.equal(asReference((await a.get('/')).text), reference('lunch-plain'));
	});

	test('its button drops the permission and starts a new attempt, which can end in a new text', async () => {
		await start(DEMO);
		await a.connected();
		a.clock.advance(61_000);
		forget(2);
		await a.post('/settings/check');
		const before = a.stub.seen.length;
		const started = await a.post('/settings/connect');
		assert.equal(started.status, 303);
		assert.match(started.headers.get('location') ?? '', new RegExp(`^${a.stub.origin}/openangel/connect/`));
		assert.match(started.headers.get('set-cookie') ?? '', /^bento_session=/);
		assert.equal(a.stub.seen.length > before, true);
		assert.equal(JSON.parse((await a.get('/personalization')).text).attempt, 'open');
		assert.equal(a.stateFile(), null);

		const handle = a.stub.handles.at(-1) ?? '';
		const { query, permission } = a.stub.approve(handle, { mode: 'keepCurrent', text: FIRST_TEXT });
		await a.get(`/settings/return?${query}`);
		assert.equal(JSON.parse((await a.get('/personalization')).text).paragraph, FIRST_TEXT);
		assert.equal(a.stateFile()?.includes(permission), true);
	});

	test('the test interface keeps its rule: connected, and nothing is sent, whatever the last read was', async () => {
		await start(DEMO);
		await a.connected();
		a.clock.advance(61_000);
		forget(1);
		await a.post('/sync');
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-gone'));
		const seen = a.stub.seen.length;
		const state = a.stateFile();
		assert.equal((await a.post('/connect')).text, '{"outcome":"connected"}');
		assert.equal(a.stub.seen.length, seen);
		assert.equal(a.stateFile(), state);
		assert.equal(JSON.parse((await a.get('/personalization')).text).state, 'expired');
	});

	test('a text that is still held keeps its page, and the button is not on it', async () => {
		await start(DEMO);
		await a.connected();
		forget();
		await a.post('/settings/check');
		const page = (await a.get('/settings')).text;
		assert.equal(asReference(page), reference('settings-unanswered'));
		assert.equal(page.includes('/settings/connect'), false);
	});

	test('after a 404 the next answer of the agent ends the state: the page goes back to what it holds', async () => {
		await start(DEMO);
		const { permission } = await a.connected();
		a.stub.setAside(permission);
		await a.post('/settings/check');
		forget(1);
		await a.post('/settings/check');
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-gone'));
		await a.post('/settings/check');
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-cleared'));
	});
});

describe('finding 5: a Check now that reached no agent says so, once', () => {
	test('with no text held the page shows the notice after the redirect, and not again', async () => {
		await start(DEMO);
		const { permission } = await a.connected();
		a.stub.setAside(permission);
		await a.post('/settings/check');
		a.stub.fault('read', { kind: 'status', status: 500 });
		const checked = await a.post('/settings/check');
		assert.equal(checked.headers.get('location'), '/settings');
		assert.match(checked.headers.get('set-cookie') ?? '', /^bento_notice=check-unreachable; Path=\/settings; Max-Age=120; HttpOnly; SameSite=Lax$/);
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-cleared-unreachable'));
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-cleared'));
	});

	test('a text that ran out shows settings-ran-out-unreachable, once', async () => {
		await start(DEMO);
		await a.connected();
		a.clock.advance(61_000);
		a.stub.fault('read', { kind: 'status', status: 500 });
		await a.post('/settings/check');
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-ran-out-unreachable'));
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-ran-out'));
	});

	test('where Bento holds a text the page is settings-unanswered with no second notice', async () => {
		await start(DEMO);
		await a.connected();
		a.stub.fault('read', { kind: 'status', status: 500 });
		await a.post('/settings/check');
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-unanswered'));
	});

	test('a Check now that was answered, or answered 404, brings no notice', async () => {
		await start(DEMO);
		const { permission } = await a.connected();
		a.stub.setAside(permission);
		await a.post('/settings/check');
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-cleared'));
		forget(1);
		await a.post('/settings/check');
		assert.equal(asReference((await a.get('/settings')).text), reference('settings-gone'));
	});

	test('no address brings it up', async () => {
		await start(DEMO);
		const { permission } = await a.connected();
		a.stub.setAside(permission);
		await a.post('/settings/check');
		for (const word of ['check-unreachable', 'unreachable', 'said=check-unreachable']) {
			assert.equal(asReference((await a.get(`/settings?said=${word}&notice=${word}`)).text), reference('settings-cleared'), word);
		}
	});
});

describe('finding 6: OA_PERSONAL_AGENT_URL is exactly an origin', () => {
	test('a value that ends in # or ?, or is not the origin the URL gives back, is refused', () => {
		for (const text of [
			'http://127.0.0.1:8787#',
			'http://127.0.0.1:8787?',
			'http://127.0.0.1:8787/#',
			'http://127.0.0.1:8787/?',
			'http://127.0.0.1:8787?x=1',
			'http://127.0.0.1:8787#x',
			'http://user@127.0.0.1:8787',
			'http:\\\\127.0.0.1:8787',
			'http://127.0.0.1:8787/',
			'http://127.0.0.1:8787/x',
			'https://agent.example#',
		]) {
			assert.equal(parseOrigin(text).kind, 'refused', text);
		}
	});

	test('an origin is allowed as it is, capitals and a default port included, and goTo is built from it', () => {
		for (const text of ['http://127.0.0.1:8787', 'http://[::1]:8787', 'https://agent.example', 'https://agent.example:8443']) {
			assert.deepEqual(parseOrigin(text), { kind: 'allowed', url: text, given: text }, text);
		}
		for (const text of ['HTTP://127.0.0.1:8787', 'http://127.0.0.1:80', 'https://Agent.example']) {
			const origin = parseOrigin(text);
			assert.equal(origin.kind === 'allowed' && origin.given, text, text);
		}
	});

	test('the service starts with such a value, answers connect unreachable, and sends nothing', async () => {
		await start({ env: { OA_PERSONAL_AGENT_URL: 'http://127.0.0.1:1#' } });
		assert.equal((await a.post('/connect')).text.startsWith('{"outcome":"unreachable"'), true);
		assert.equal(a.stub.seen.length, 0);
	});
});
