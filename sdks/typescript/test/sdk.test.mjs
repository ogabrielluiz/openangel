import { test } from 'node:test';
import assert from 'node:assert/strict';
import { copyFile, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createServer } from 'node:http';
import { once } from 'node:events';
import { createHash } from 'node:crypto';
import { setTimeout as delay } from 'node:timers/promises';
import { OpenAngel, OpenAngelError } from '../dist/index.js';

const session = 'one-signed-in-browser';
const callback = 'https://reports.example/agent/return';
const when = (ms) => new Date(Date.now() + ms).toISOString();
const registration = Buffer.alloc(32, 3).toString('base64url');
const code = Buffer.alloc(32, 5).toString('base64url');
const question = 'What do you like for lunch?';
const purpose = 'Suggest meals';
const active = (version, text, deadline = when(60000)) => ({
	status: 'active', question, purpose, askBy: null,
	answer: text === null ? null : { text, version, useBy: deadline },
});

async function peer(t) {
	const root = await mkdtemp(join(tmpdir(), 'openangel-test-'));
	const calls = [];
	const replies = [];
	const server = createServer(async (req, res) => {
		const parts = [];
		for await (const part of req) parts.push(part);
		calls.push({ route: req.url, auth: req.headers.authorization, body: Buffer.concat(parts).toString() });
		const reply = replies.shift() ?? [500];
		const [status, data] = typeof reply === 'function' ? await reply() : reply;
		res.writeHead(status, { 'Content-Type': 'text/plain', Location: '/secret-trap' });
		res.end(JSON.stringify(data));
	});
	server.listen(0, '127.0.0.1');
	await once(server, 'listening');
	const issuer = 'http://127.0.0.1:' + server.address().port;
	const app = new OpenAngel(issuer, callback);
	const factsPath = join(root, 'facts');
	const opts = { question, purpose, account: 'signed-in', factsPath, autoRefresh: false };
	const grant = app.credentials('reports', 'a b:c+%');
	const open = async (options = opts) => {
		const recipient = await app.recipient(grant, options);
		t.after(() => recipient.close());
		return recipient;
	};
	t.after(async () => {
		server.closeAllConnections();
		server.close();
		await rm(root, { recursive: true, force: true });
	});
	const metadata = {
		issuer, version: '0.2', tokenEndpoint: issuer + '/openangel/token',
		permissionsEndpoint: issuer + '/openangel/permissions', connectEndpoint: issuer + '/openangel/connect/',
		registration: { profile: 'owner-approval-v1', endpoint: issuer + '/openangel/registrations',
			approvalEndpoint: issuer + '/openangel/register/', challengeMethod: 'S256' },
	};
	const approval = callback + '?' + new URLSearchParams({ iss: issuer, request: 'request1', permission: 'p1' });
	return { app, issuer, metadata, calls, replies, factsPath, opts, open, grant, approval };
}

const token = [200, { access_token: 'example-token', token_type: 'Bearer', expires_in: 60 }];
const started = () => [201, { request: 'request1', decideBy: when(30000) }];

test('rejects ambiguous origins and returns before any requests', () => {
	for (const bad of ['http://localhost', 'https://me.example/', 'https://me.example?', 'https://u@me.example',
		'http://127.1', 'http://untrusted.example', 'file:///tmp', 'https://me.example#']) {
		assert.throws(() => new OpenAngel(bad, callback), OpenAngelError);
	}
	for (const bad of ['https://me.example/back', 'https://user@reports.example/a', 'http://127.0.0.1/back',
		callback + '#', callback + '?', callback + '/..', callback + '//x', callback + '%23']) {
		assert.throws(() => new OpenAngel('https://me.example', bad), OpenAngelError);
	}
});

test('discovery refuses endpoint substitution and redirects, and recognizes disabled registration', async t => {
	const { app, metadata, calls, replies } = await peer(t);
	replies.push([302, {}], [200, { ...metadata, issuer: 'https://other.example' }],
		[200, { ...metadata, registration: { ...metadata.registration, endpoint: 'https://other.example' } }],
		[200, { ...metadata, tokenEndpoint: 'https://other.example' }], [200, { ...metadata, registration: null }]);
	for (let i = 0; i < 4; ++i) await assert.rejects(app.startRegistration(session), OpenAngelError);
	assert.equal((await app.discover()).canRegister, false);
	assert.deepEqual(calls.map(c => c.route), Array(5).fill('/openangel/discovery'));
	assert.ok(calls.every(c => !c.auth));
});

test('registration checks the browser, issuer and callback before sending one verifier', async t => {
	const { app, issuer, metadata, calls, replies } = await peer(t);
	replies.push([200, metadata], [201, { registration, decideBy: when(30000) }],
		[201, {clientId:'cid', clientSecret:'secret-for-tests'}]);
	assert.equal(await app.startRegistration(session), issuer + '/openangel/register/' + registration);
	const query = new URLSearchParams({ registration, iss: issuer, code });
	const target = callback + '?' + query;
	for (const bad of [target + '&iss=x', target + '#', target.replace('reports.', 'alien.'),
		target.replace('127.0.0.1', '127.0.0.2'), target + '&permission=p1', target + '&code=x']) {
		await assert.rejects(app.finishRegistration(session, bad), OpenAngelError);
	}
	await assert.rejects(app.finishRegistration('other', target), OpenAngelError);
	assert.equal(calls.length, 2);
	const credentials = await app.finishRegistration(session, target);
	assert.equal(credentials.clientId, 'cid');
	assert.equal(credentials.clientSecret, 'secret-for-tests');
	assert.ok(!JSON.stringify(credentials).includes('secret-for-tests'));
	const proof = JSON.parse(calls[2].body);
	assert.equal(proof.code, code);
	assert.equal(proof.returnAddress, callback);
	assert.equal(createHash('sha256').update(proof.codeVerifier).digest('base64url'), JSON.parse(calls[1].body).codeChallenge);
	await assert.rejects(app.finishRegistration(session, target), OpenAngelError);
	assert.equal(calls.length, 3);
});

test('manual provisioning, one token renewal, one-use callback, monotone receipt and terminal restart', async t => {
	const { issuer, open, calls, replies, factsPath, opts, approval } = await peer(t);
	const recipient = await open();
	replies.push(token, [401], token, started(), [200, active(3, 'first answer')]);
	assert.equal(await recipient.start(session), issuer + '/openangel/connect/request1');
	assert.equal(calls[0].auth, 'Basic ' + Buffer.from('reports:a+b%3Ac%2B%25').toString('base64'));
	assert.equal(await recipient.finish('other', approval), 'ignored');
	assert.equal(await recipient.finish(session, approval + '&permission=x'), 'ignored');
	assert.equal(await recipient.finish(session, approval), 'connected');
	assert.equal(await recipient.finish(session, approval), 'ignored');
	assert.equal((await recipient.current()).paragraph, 'first answer');
	assert.ok(!(await readFile(factsPath, 'utf8')).includes('first answer'));
	replies.push([200, active(3, 'changed')], [200, active(2, 'old')], [302], [503],
		[200, active(3, null)], [200, active(1, 'again')]);
	for (let i = 0; i < 4; ++i) {
		assert.equal(await recipient.sync(), 'unreachable');
		assert.equal((await recipient.current()).paragraph, 'first answer');
	}
	assert.equal(await recipient.sync(), 'cleared');
	assert.equal((await recipient.current()).paragraph, null);
	assert.equal(await recipient.sync(), 'updated');
	await recipient.close();
	await assert.rejects(open({ ...opts, account: 'another' }), OpenAngelError);
	const restored = await open();
	assert.equal((await restored.current()).state, 'expired');
	replies.push(token, [200, { status: 'revoked', answer: { text: 'discard' } }]);
	assert.equal(await restored.sync(), 'revoked');
	assert.equal(calls.at(-1).route, '/openangel/permissions/p1?received=3');
	assert.ok(!calls.some(c => c.route === '/secret-trap'));
	await restored.close();
	const ended = await open();
	const count = calls.length;
	assert.equal(await ended.sync(), 'revoked');
	assert.equal(calls.length, count);
});

test('a return must name the personal agent that was asked, once', async t => {
	const { issuer, open, calls, replies, approval } = await peer(t);
	const recipient = await open();
	replies.push(token, started(), [200, active(1, 'first answer')]);
	await recipient.start(session);
	const named = 'iss=' + encodeURIComponent(issuer);
	for (const other of ['', 'iss=&', 'iss=https%3A%2F%2Fanother-agent.example&', named + '%2F&', named + '&' + named + '&']) {
		assert.equal(await recipient.finish(session, approval.replace(named + '&', other)), 'ignored', other);
	}
	assert.equal(calls.length, 2);
	assert.equal(await recipient.finish(session, approval), 'connected');
});

test('first reads retry with the request and elapsed text becomes unusable on the clock', async t => {
	const { open, calls, replies, approval } = await peer(t);
	const recipient = await open();
	replies.push(token, started(), [503], () => [200, active(1, 'temporary', when(850))]);
	await recipient.start(session);
	const before = Date.now();
	assert.equal(await recipient.finish(session, approval), 'waiting');
	for (let i = 0; i < 60 && (await recipient.current()).state !== 'active'; i++) await delay(30);
	assert.ok(Date.now() - before >= 990);
	assert.equal((await recipient.current()).paragraph, 'temporary');
	assert.deepEqual(calls.slice(2).map(c => c.route), Array(2).fill('/openangel/permissions/p1?request=request1'));
	await delay(950);
	assert.equal((await recipient.current()).state, 'expired');
	assert.equal(calls.length, 4);
});

test('a first terminal status wins, and a new question is always explicit', async t => {
	const { open, calls, replies, approval } = await peer(t);
	const recipient = await open();
	replies.push(token, started(), [200, { status: 'expired', answer: {text: 'invalid'} }]);
	await recipient.start(session);
	assert.equal(await recipient.finish(session, approval), 'connected');
	assert.deepEqual(await recipient.current(), {
		state: 'expired', connected: false, attempt: 'none', paragraph: null, version: null, useBy: null,
	});
	assert.equal(await recipient.sync(), 'permission-expired');
	assert.equal(calls.length, 3);
	replies.push(started(), [404]);
	await recipient.start(session);
	assert.equal(await recipient.finish(session, approval), 'refused');
	assert.equal((await recipient.current()).attempt, 'none');
});

test('a stale question never sends the person to an expired decision page', async t => {
	const { open, replies } = await peer(t);
	const recipient = await open();
	replies.push(token, [201, { request: 'stale', decideBy: when(-100) }]);
	await assert.rejects(recipient.start(session), OpenAngelError);
	assert.equal((await recipient.current()).attempt, 'none');
});

test('receipt is unusable during a read, even when its answer runs out in flight', async t => {
	const { open, calls, replies, factsPath, opts, approval } = await peer(t);
	const recipient = await open();
	const entered = Promise.withResolvers();
	const leave = Promise.withResolvers();
	replies.push(token, started(), () => [200, active(1, 'brief', when(500))], async () => {
		entered.resolve();
		await leave.promise;
		return [200, { status: 'revoked' }];
	});
	await recipient.start(session);
	assert.equal(await recipient.finish(session, approval), 'connected');
	const pending = recipient.sync();
	try {
		await entered.promise;
		assert.equal(JSON.parse(await readFile(factsPath, 'utf8')).permission, null);
		await delay(600);
		assert.equal((await recipient.current()).paragraph, null);
		assert.equal(JSON.parse(await readFile(factsPath, 'utf8')).permission, null);
		const recovered = await open({ ...opts, factsPath: await copyRecord(factsPath) });
		assert.equal((await recovered.current()).state, 'none');
		assert.equal(await recovered.sync(), 'not-connected');
		assert.equal(calls.length, 4);
	} finally {
		leave.resolve();
	}
	assert.equal(await pending, 'revoked');
});

async function copyRecord(path) {
	await copyFile(path, path + '.snapshot');
	return path + '.snapshot';
}

test('automatic refresh can replace and revoke an answer without a browser', async t => {
	const { open, calls, replies, opts, approval } = await peer(t);
	const recipient = await open({ ...opts, stopWithinSeconds: 2, autoRefresh: true });
	replies.push(token, started(), () => [200, active(1, 'original', when(1800))],
		() => [200, active(2, 'newer', when(1800))], [200, { status: 'revoked' }]);
	await recipient.start(session);
	assert.equal(await recipient.finish(session, approval), 'connected');
	for (let i = 0; i < 50 && (await recipient.current()).state !== 'revoked'; ++i) await delay(80);
	assert.equal((await recipient.current()).state, 'revoked');
	assert.deepEqual(calls.slice(3).map(c => c.route), ['/openangel/permissions/p1?received=1', '/openangel/permissions/p1?received=2']);
});

test('invalid inputs and damaged receipts fail before network access', async t => {
	const { open, opts, calls, factsPath, issuer } = await peer(t);
	for (const change of [{ question: 'a\u200bb' }, { purpose: 'x\ny' }, { account: ' ' },
		{ lastsSeconds: 0 }, { stopWithinSeconds: 2_592_001 }]) {
		await assert.rejects(open({ ...opts, ...change }), OpenAngelError);
	}
	const otherApp = new OpenAngel(issuer, callback + '/other');
	const credentials = otherApp.credentials('cid', 'key');
	await assert.rejects(new OpenAngel(issuer, callback).recipient(credentials, opts), OpenAngelError);
	await writeFile(factsPath, '{"format":');
	await assert.rejects(open(), OpenAngelError);
	assert.equal(calls.length, 0);
});
