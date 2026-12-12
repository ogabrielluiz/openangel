import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import type { Server } from 'node:http';
import { after, before, beforeEach, test } from 'node:test';
import { parseOrigin } from '../src/config.ts';
import { basicHeader, createClient, formEncode } from '../../../sdks/typescript/src/core/client.ts';
import type { ClientOptions, PersonalAgentClient } from '../../../sdks/typescript/src/core/client.ts';
import { testClock } from '../support/clock.ts';
import { startStub } from '../support/stub.ts';
import type { Stub } from '../support/stub.ts';
import { loadExchange, recordedAsk, recordedBody, recordedCredentials, recordedHandle } from '../support/wire.ts';
import { START } from '../support/world.ts';

const clock = testClock(START);
const credentials = recordedCredentials('bento');
const ask = recordedAsk('bento-asks');
let stub: Stub;
let trap: Server;
let trapHits: string[] = [];
let trapUrl = '';

before(async () => {
	stub = await startStub({ now: clock.now, companies: ['bento'] });
	trap = createServer((req, res) => {
		trapHits.push(`${req.method} ${req.url} ${req.headers.authorization ?? ''}`);
		res.end('{}');
	});
	await new Promise<void>((resolve) => trap.listen(0, '127.0.0.1', resolve));
	const address = trap.address();
	trapUrl = `http://127.0.0.1:${typeof address === 'object' && address !== null ? address.port : 0}`;
});

after(async () => {
	await stub.close();
	trap.closeAllConnections();
	await new Promise((resolve) => trap.close(resolve));
});

beforeEach(() => {
	clock.set(START);
	stub.seen.length = 0;
	trapHits = [];
});

function client(patch: Partial<ClientOptions> = {}): PersonalAgentClient {
	return createClient({
		origin: parseOrigin(stub.origin),
		clientId: credentials.id,
		clientSecret: credentials.secret,
		account: ask.account,
		lastsSeconds: ask.lastsSeconds,
		stopWithinSeconds: ask.stopWithinSeconds,
		asking: { question: ask.question, purpose: ask.purpose },
		timeoutMs: 300,
		clock,
		...patch,
	});
}

async function permission(): Promise<{ id: string; handle: string }> {
	const { handle } = await (async () => {
		const created = await client().createRequest();
		if (created.kind !== 'created') throw new Error('request failed');
		return created;
	})();
	return { id: stub.approve(handle, { mode: 'keepCurrent', text: 'I like soup.' }).permission, handle };
}

const tokenCount = () => stub.seen.filter((entry) => entry.path === '/openangel/token').length;

test('the token request is the recorded one: Basic with form-encoded credentials and a client credentials grant', async () => {
	await client().createRequest();
	const first = stub.seen[0];
	const recorded = loadExchange('bento-token').request;
	assert.equal(first?.method, recorded.method);
	assert.equal(first?.path, recorded.path);
	assert.equal(first?.headers['authorization'], recorded.headers['authorization']);
	assert.equal(first?.headers['content-type'], recorded.headers['content-type']);
	assert.equal(first?.body, recorded.body);
});

test('credentials are form-encoded before Base64, as RFC 6749 appendix B says', () => {
	assert.equal(formEncode('a b:c/é+%'), 'a+b%3Ac%2F%C3%A9%2B%25');
	const header = basicHeader('id one', 's:e/c');
	assert.equal(Buffer.from(header.slice(6), 'base64').toString('utf8'), 'id+one:s%3Ae%2Fc');
});

test('a request carries the five members and the bearer token, and a token is reused', async () => {
	const subject = client();
	const created = await subject.createRequest();
	assert.equal(created.kind, 'created');
	assert.equal(created.kind === 'created' && created.handle, stub.handles.at(-1));
	const post = stub.seen.find((entry) => entry.method === 'POST' && entry.path === '/openangel/permissions');
	assert.deepEqual(JSON.parse(post?.body ?? 'null'), {
		question: ask.question,
		purpose: ask.purpose,
		account: ask.account,
		lastsSeconds: ask.lastsSeconds,
		stopWithinSeconds: ask.stopWithinSeconds,
	});
	assert.equal(post?.headers['content-type'], 'application/json');
	assert.match(String(post?.headers['authorization']), /^Bearer .+/);
	await subject.createRequest();
	assert.equal(tokenCount(), 1);
});

test('a token past its expires_in is replaced', async () => {
	const subject = client();
	await subject.createRequest();
	clock.advance(3600 * 1000 - 1);
	await subject.createRequest();
	assert.equal(tokenCount(), 1);
	clock.advance(1);
	await subject.createRequest();
	assert.equal(tokenCount(), 2);
});

test('a 401 gets exactly one new token and one more try, however new the token was', async () => {
	const subject = client();
	await subject.createRequest();
	stub.expireTokens();
	stub.seen.length = 0;
	const created = await subject.createRequest();
	assert.equal(created.kind, 'created');
	assert.deepEqual(stub.seen.map((entry) => `${entry.method} ${entry.path}`), [
		'POST /openangel/permissions',
		'POST /openangel/token',
		'POST /openangel/permissions',
	]);
});

test('a second 401 is no usable response and asks for no third token', async () => {
	const subject = client();
	stub.fault('request', { kind: 'status', status: 401 });
	stub.fault('request', { kind: 'status', status: 401 });
	const created = await subject.createRequest();
	assert.equal(created.kind, 'unusable');
	assert.equal(tokenCount(), 2);
	assert.equal(stub.seen.filter((entry) => entry.path === '/openangel/permissions').length, 2);
});

test('a refused token request is no usable response and nothing else is sent', async () => {
	const created = await client({ clientSecret: 'wrong' }).createRequest();
	assert.equal(created.kind, 'unusable');
	assert.deepEqual(stub.seen.map((entry) => entry.path), ['/openangel/token']);
	stub.fault('token', { kind: 'json', body: { access_token: 'x', token_type: 'Bearer' } });
	assert.equal((await client().createRequest()).kind, 'unusable');
});

test('a request answered with anything but a 201 that keeps the contract gives no usable response', async () => {
	const faults = [
		{ kind: 'status', status: 400 }, { kind: 'status', status: 429 }, { kind: 'status', status: 500 },
		{ kind: 'json', body: { request: 'r_1', decideBy: '2026-12-01T12:15:00Z' } },
		{ kind: 'raw', body: 'not json' },
		{ kind: 'redirect', location: `${trapUrl}/openangel/permissions` },
	] as const;
	for (const fault of faults) {
		stub.fault('request', fault);
		assert.equal((await client().createRequest()).kind, 'unusable', JSON.stringify(fault));
	}
	assert.deepEqual(trapHits, []);
});

test('a 201 that breaks the contract is ignored whole', async () => {
	const bodies = [{ request: 'bad handle', decideBy: '2026-12-01T12:15:00Z' }, { request: 'r_1', decideBy: 'soon' }, [], 'x'];
	for (const body of bodies) {
		stub.fault('request', { kind: 'json', status: 201, body });
		assert.equal((await client().createRequest()).kind, 'unusable', JSON.stringify(body));
	}
});

test('a read asks with request first and with received after, never both', async () => {
	const { id, handle } = await permission();
	const subject = client();
	assert.equal((await subject.readPermission(id, { kind: 'request', handle, decideBy: Infinity })).kind, 'answer');
	assert.equal((await subject.readPermission(id, { kind: 'received', version: 1 })).kind, 'answer');
	const paths = stub.seen.filter((entry) => entry.method === 'GET').map((entry) => entry.path);
	assert.deepEqual(paths, [`/openangel/permissions/${id}?request=${handle}`, `/openangel/permissions/${id}?received=1`]);
});

test('a read answered 404 is told apart, and any other status is no usable response', async () => {
	const { id, handle } = await permission();
	const subject = client();
	assert.equal((await subject.readPermission('p_unknown', { kind: 'request', handle, decideBy: Infinity })).kind, 'not-found');
	for (const status of [400, 403, 429, 500, 503]) {
		stub.fault('read', { kind: 'status', status });
		assert.equal((await subject.readPermission(id, { kind: 'request', handle, decideBy: Infinity })).kind, 'unusable', String(status));
	}
	stub.fault('read', { kind: 'status', status: 404 });
	assert.equal((await subject.readPermission(id, { kind: 'request', handle, decideBy: Infinity })).kind, 'not-found');
});

test('a 200 is read whatever media type it names, and a body that breaks the contract is no usable response', async () => {
	const { id, handle } = await permission();
	const subject = client();
	const body = JSON.stringify(recordedBody('bento-first-read'));
	stub.fault('read', { kind: 'raw', body, contentType: 'text/plain' });
	assert.equal((await subject.readPermission(id, { kind: 'request', handle, decideBy: Infinity })).kind, 'answer');
	for (const broken of ['not json', '[]', '{"status":"active"}', 'ÿþ']) {
		stub.fault('read', { kind: 'raw', body: broken });
		assert.equal((await subject.readPermission(id, { kind: 'request', handle, decideBy: Infinity })).kind, 'unusable', broken);
	}
});

test('a read that hangs gives up within the time limit', async () => {
	const { id, handle } = await permission();
	stub.fault('read', { kind: 'hang' });
	const started = Date.now();
	const reply = await client({ timeoutMs: 200 }).readPermission(id, { kind: 'request', handle, decideBy: Infinity });
	assert.equal(reply.kind, 'unusable');
	assert.ok(Date.now() - started < 1000);
});

test('a token request that hangs gives up within the time limit, and a slow reply under it is used', async () => {
	stub.fault('token', { kind: 'hang' });
	const started = Date.now();
	assert.equal((await client({ timeoutMs: 200 }).createRequest()).kind, 'unusable');
	assert.ok(Date.now() - started < 1000);
	stub.fault('request', { kind: 'slow', ms: 100 });
	assert.equal((await client({ timeoutMs: 400 }).createRequest()).kind, 'created');
});

test('a redirect from any of the three paths is not followed and carries nothing to the other host', async () => {
	const { id, handle } = await permission();
	const target = `${trapUrl}/anywhere`;
	stub.fault('token', { kind: 'redirect', location: target });
	assert.equal((await client().createRequest()).kind, 'unusable');
	const subject = client();
	stub.fault('read', { kind: 'redirect', location: target });
	assert.equal((await subject.readPermission(id, { kind: 'request', handle, decideBy: Infinity })).kind, 'unusable');
	assert.deepEqual(trapHits, []);
});

test('a connection that fails is no usable response, for a request and for a read', async () => {
	const server = createServer();
	await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
	const address = server.address();
	const port = typeof address === 'object' && address !== null ? address.port : 0;
	await new Promise((resolve) => server.close(resolve));
	const subject = client({ origin: parseOrigin(`http://127.0.0.1:${port}`) });
	assert.equal((await subject.createRequest()).kind, 'unusable');
	assert.equal((await subject.readPermission('p_1', { kind: 'received', version: 0 })).kind, 'unusable');
});

test('an origin the agent refused is never contacted', async () => {
	const subject = client({ origin: { kind: 'refused', reason: 'not HTTPS', given: 'http://refused.example' } });
	assert.equal((await subject.createRequest()).kind, 'unusable');
	assert.equal((await subject.readPermission('p_1', { kind: 'received', version: 0 })).kind, 'unusable');
	assert.deepEqual(stub.seen, []);
});

test('the handle of a request is the recorded kind and the connect address adds nothing', () => {
	assert.equal(recordedHandle('bento-asks'), 'r_AAAAAAAAAAc');
	assert.equal(client().connectUrl('r_AAAAAAAAAAc'), `${stub.origin}/openangel/connect/r_AAAAAAAAAAc`);
});

test('a shutdown signal stops a request that is under way', async () => {
	const { id, handle } = await permission();
	const shutdown = new AbortController();
	stub.fault('read', { kind: 'hang' });
	const pending = client({ timeoutMs: 3000, shutdown: shutdown.signal }).readPermission(id, { kind: 'request', handle, decideBy: Infinity });
	setTimeout(() => shutdown.abort(), 50);
	const started = Date.now();
	assert.equal((await pending).kind, 'unusable');
	assert.ok(Date.now() - started < 1000);
});
