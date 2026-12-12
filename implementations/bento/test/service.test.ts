import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { chmodSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, test } from 'node:test';
import { MAIN, serviceEnv, startService } from '../support/service.ts';
import type { Running } from '../support/service.ts';
import { startStub } from '../support/stub.ts';
import type { Stub } from '../support/stub.ts';
import { recordedCredentials } from '../support/wire.ts';
import { FIRST_TEXT } from '../support/world.ts';

let dir = '';
let stub: Stub;
const running: Running[] = [];
const credentials = recordedCredentials('bento');

beforeEach(async () => {
	dir = mkdtempSync(join(tmpdir(), 'oa-service-'));
	stub = await startStub({ now: Date.now, companies: ['bento'], decideWithinMs: 60_000 });
});

afterEach(async () => {
	for (const service of running.splice(0)) await service.stop();
	await stub.close();
	rmSync(dir, { recursive: true, force: true });
});

const statePath = () => join(dir, 'state.json');
const fileText = () => (existsSync(statePath()) ? readFileSync(statePath(), 'utf8') : '');

async function start(patch: Record<string, string> = {}, origin = stub.origin): Promise<Running> {
	const env = await serviceEnv(origin, statePath(), { OA_CLIENT_SECRET: credentials.secret, ...patch });
	const service = await startService(env, dir);
	running.push(service);
	return service;
}

async function stopLatest(): Promise<void> {
	const service = running.pop();
	assert.ok(service);
	await service.stop();
}

async function expectRecoveryRefusal(patch: Record<string, string> = {}): Promise<void> {
	const env = await serviceEnv(stub.origin, statePath(), { OA_CLIENT_SECRET: credentials.secret, ...patch });
	const result = spawnSync('node', [MAIN], { cwd: dir, env: { PATH: process.env['PATH'] ?? '', ...env }, encoding: 'utf8', timeout: 5000 });
	assert.equal(result.status, 1);
	assert.match(result.stderr, /cannot recover recipient state; check OA_STATE_PATH and OA_FACTS_PATH/);
	assert.equal(result.stderr.includes(FIRST_TEXT), false);
}

async function connect(service: Running): Promise<{ permission: string; handle: string }> {
	const started = await service.call('POST', '/connect');
	assert.equal(started.body['outcome'], 'started');
	const handle = stub.handles.at(-1) ?? '';
	const { query, permission } = stub.approve(handle, { mode: 'keepCurrent', text: FIRST_TEXT });
	assert.deepEqual((await service.call('GET', `/return?${query}`)).body, { outcome: 'connected' });
	return { permission, handle };
}

test('it is ready within 2 seconds from another working directory and sends nothing until asked', async () => {
	const service = await start();
	assert.ok(service.startedInMs < 2000, `ready in ${service.startedInMs} ms`);
	assert.deepEqual((await service.call('GET', '/personalization')).body, {
		attempt: 'none', state: 'none', paragraph: null, version: null, useBy: null,
	});
	await new Promise((resolve) => setTimeout(resolve, 300));
	assert.deepEqual(stub.seen, []);
	assert.ok(MAIN.startsWith('/'));
});

test('the configured question and purpose appear on the page and in the request', async () => {
	const question = 'What weekday lunches should we plan?';
	const purpose = 'Prepare a weekly lunch plan';
	const service = await start({ OA_QUESTION: question, OA_PURPOSE: purpose });
	const page = await (await fetch(`${service.base}/settings`)).text();
	assert.ok(page.includes(question));
	assert.ok(page.includes(purpose));

	assert.equal((await service.call('POST', '/connect')).body['outcome'], 'started');
	const post = stub.seen.find((entry) => entry.method === 'POST' && entry.path === '/openangel/permissions');
	assert.deepEqual(JSON.parse(post?.body ?? 'null'), {
		question, purpose, account: 'ana@mail.example', lastsSeconds: 2592000, stopWithinSeconds: 86400,
	});
});

test('the whole walk: connect, return in the same browser session, sync, revision, revocation', async () => {
	const service = await start();
	const started = await service.call('POST', '/connect');
	assert.deepEqual(started.body, { outcome: 'started', goTo: `${stub.origin}/openangel/connect/${stub.handles[0]}` });
	const cookie = started.cookies[0] ?? '';
	assert.match(cookie, /Path=\//);
	assert.doesNotMatch(cookie, /Secure/i);
	assert.doesNotMatch(cookie, /SameSite=Strict/i);
	assert.equal((await service.call('GET', '/personalization')).body['attempt'], 'open');

	const handle = stub.handles[0] ?? '';
	const { query, permission } = stub.approve(handle, { mode: 'keepCurrent', text: FIRST_TEXT });
	assert.deepEqual((await service.call('GET', `/return?${query}`, null)).body, { outcome: 'ignored' });
	assert.deepEqual((await service.call('GET', `/return?${query}`, 'bento_session=forged')).body, { outcome: 'ignored' });
	assert.deepEqual((await service.call('GET', `/return?${query}`)).body, { outcome: 'connected' });
	const held = (await service.call('GET', '/personalization')).body;
	assert.equal(held['state'], 'active');
	assert.equal(held['paragraph'], FIRST_TEXT);
	assert.equal(held['version'], 1);
	assert.match(String(held['useBy']), /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d+)?Z$/);
	assert.equal(held['attempt'], 'none');
	assert.deepEqual((await service.call('POST', '/connect')).body, { outcome: 'connected' });
	assert.deepEqual((await service.call('POST', '/sync')).body, { outcome: 'unchanged' });
	stub.revise(permission, 'A new text.');
	assert.deepEqual((await service.call('POST', '/sync')).body, { outcome: 'updated' });
	assert.equal(fileText().includes('A new text.'), true);
	stub.revoke(permission);
	assert.deepEqual((await service.call('POST', '/sync')).body, { outcome: 'revoked' });
	assert.equal(fileText().includes('A new text.'), false);
	assert.deepEqual((await service.call('POST', '/sync')).body, { outcome: 'revoked' });
});

test('a restart with the same state file reports the same state, and an open attempt is over', async () => {
	const service = await start();
	await connect(service);
	const before = (await service.call('GET', '/personalization')).body;
	await service.call('POST', '/connect');
	await service.stop();
	running.length = 0;
	const again = await start();
	assert.deepEqual((await again.call('GET', '/personalization')).body, before);
	assert.deepEqual((await again.call('POST', '/sync')).body, { outcome: 'unchanged' });
});

for (const expires of [false, true]) {
	test(`an interrupted later read abandons the connection ${expires ? 'after clock expiry' : 'while the answer is usable'}`, async () => {
		const clock = await withOffsetStub();
		const patch = { BENTO_CLOCK_OFFSET_FILE: clock.file };
		const service = await start(patch);
		const { permission } = await connect(service);
		const active = (await service.call('GET', '/personalization')).body;
		const stale = fileText();
		const gate = Promise.withResolvers<void>();
		stub.fault('read', { kind: 'gate', open: gate.promise });
		stub.revoke(permission);
		const pending = service.call('POST', '/sync').then(() => 'replied', () => 'disconnected');
		try {
			assert.equal(await eventually(() => stub.count('read') === 2), true);
			assert.deepEqual((await service.call('GET', '/personalization')).body, active);
			if (expires) {
				clock.shift(86_401);
				assert.equal(await eventually(() => !fileText().includes(FIRST_TEXT)), true);
			}
			assert.equal(service.process.kill('SIGKILL'), true);
			await stopLatest();
			assert.equal(service.process.signalCode, 'SIGKILL');
			assert.equal(await pending, 'disconnected');
		} finally {
			gate.resolve();
		}

		const requests = stub.seen.length;
		for (const restore of [false, true]) {
			if (restore) writeFileSync(statePath(), stale);
			const again = await start(patch);
			const view = (await again.call('GET', '/personalization')).body;
			assert.equal(view['state'], 'none');
			assert.equal(view['paragraph'], null);
			assert.equal(fileText().includes(FIRST_TEXT), false);
			assert.deepEqual((await again.call('POST', '/sync')).body, { outcome: 'not-connected' });
			assert.equal(stub.seen.length, requests);
			await stopLatest();
		}
	});
}

test('a completed 503 lets a still usable answer keep its exact deadline across a restart', async () => {
	const service = await start();
	await connect(service);
	const before = (await service.call('GET', '/personalization')).body;
	assert.equal(before['state'], 'active');
	stub.fault('read', { kind: 'status', status: 503 });
	assert.equal((await service.call('POST', '/sync')).body['outcome'], 'unreachable');
	await stopLatest();
	const again = await start();
	assert.deepEqual((await again.call('GET', '/personalization')).body, before);
});

test('restoring the active state file after revocation leaves no answer or permission read', async () => {
	const service = await start();
	const { permission } = await connect(service);
	const stale = fileText();
	assert.ok(stale.includes(FIRST_TEXT));
	stub.revoke(permission);
	assert.deepEqual((await service.call('POST', '/sync')).body, { outcome: 'revoked' });
	const facts = readFileSync(`${statePath()}.facts`, 'utf8');
	assert.equal(facts.includes(FIRST_TEXT), false);
	assert.equal(facts.includes(createHash('sha256').update(stale).digest('hex')), false);
	await stopLatest();
	writeFileSync(statePath(), stale);
	const abandoned = `${statePath()}.12345678-1234-1234-1234-123456789abc.tmp`;
	const other = `${statePath()}.notes.tmp`;
	writeFileSync(abandoned, stale);
	writeFileSync(other, 'keep');

	const reads = stub.seen.length;
	const again = await start();
	const view = (await again.call('GET', '/personalization')).body;
	assert.equal(view['state'], 'revoked');
	assert.equal(view['paragraph'], null);
	assert.equal(fileText().includes(FIRST_TEXT), false);
	assert.equal(existsSync(abandoned), false);
	assert.equal(readFileSync(other, 'utf8'), 'keep');
	assert.equal((await (await fetch(`${again.base}/settings`)).text()).includes(FIRST_TEXT), false);
	assert.deepEqual((await again.call('POST', '/sync')).body, { outcome: 'revoked' });
	assert.equal(stub.seen.length, reads);
});

test('a superseded active file loses its text and keeps the last receipt across two restarts', async () => {
	const patch = { OA_FACTS_PATH: join(dir, 'recovery', 'current') };
	const service = await start(patch);
	const { permission } = await connect(service);
	const stale = fileText();
	const revised = 'A newer answer for lunch.';
	stub.revise(permission, revised);
	assert.deepEqual((await service.call('POST', '/sync')).body, { outcome: 'updated' });
	const current = fileText();
	assert.ok(current.includes(revised));
	assert.equal(existsSync(`${statePath()}.facts`), false);
	await stopLatest();
	const readCount = stub.seen.length;
	for (const restored of [stale, current]) {
		writeFileSync(statePath(), restored);
		const again = await start(patch);
		const view = (await again.call('GET', '/personalization')).body;
		assert.equal(view['state'], 'expired');
		assert.equal(view['paragraph'], null);
		assert.equal(stub.seen.length, readCount);
		assert.equal(fileText().includes(FIRST_TEXT) || fileText().includes(revised), false);
		await stopLatest();
	}
	const again = await start(patch);
	assert.deepEqual((await again.call('POST', '/sync')).body, { outcome: 'updated' });
	assert.equal(stub.seen.at(-1)?.path, `/openangel/permissions/${permission}?received=2`);
	assert.equal((await again.call('GET', '/personalization')).body['paragraph'], revised);
});

test('a dropped permission stays gone after a stale file is restored', async () => {
	const service = await start();
	const { permission } = await connect(service);
	const stale = fileText();
	stub.setAside(permission);
	assert.deepEqual((await service.call('POST', '/sync')).body, { outcome: 'cleared' });
	stub.fault('read', { kind: 'status', status: 404 });
	stub.fault('read', { kind: 'status', status: 404 });
	await service.call('POST', '/sync');
	assert.equal((await fetch(`${service.base}/settings/connect`, { method: 'POST', redirect: 'manual' })).status, 303);
	assert.equal(existsSync(statePath()), false);
	await stopLatest();
	writeFileSync(statePath(), stale);
	const again = await start();
	assert.equal((await again.call('GET', '/personalization')).body['state'], 'none');
	assert.deepEqual((await again.call('POST', '/sync')).body, { outcome: 'not-connected' });
	assert.equal(existsSync(statePath()), false);
});

test('missing, corrupt, mismatched and aliased facts refuse to start', async () => {
	const service = await start();
	await connect(service);
	const state = fileText();
	const factsPath = `${statePath()}.facts`;
	const facts = readFileSync(factsPath);
	const readCount = stub.seen.length;
	await stopLatest();
	rmSync(factsPath);
	await expectRecoveryRefusal();
	writeFileSync(factsPath, '{');
	await expectRecoveryRefusal();
	writeFileSync(factsPath, facts);
	await expectRecoveryRefusal({ OA_ACCOUNT: 'other@mail.example' });
	await expectRecoveryRefusal({ OA_FACTS_PATH: `${dir}/./state.json` });
	assert.equal(fileText(), state);
	assert.equal(stub.seen.length, readCount);
});

test('a failed facts save drops the answer and refuses to serve it after a restore', async () => {
	const root = join(dir, 'recovery');
	const patch = { OA_FACTS_PATH: join(root, 'current') };
	const service = await start(patch);
	const { permission } = await connect(service);
	const stale = fileText();
	stub.revoke(permission);
	const reads = stub.count('read');
	chmodSync(root, 0o500);
	try {
		assert.equal((await service.call('POST', '/sync')).status, 500);
		assert.equal((await service.call('GET', '/personalization')).status, 500);
		assert.equal(fileText().includes(FIRST_TEXT), false);
	} finally {
		chmodSync(root, 0o700);
	}
	await stopLatest();
	writeFileSync(statePath(), stale);
	const restarted = await start(patch);
	const view = (await restarted.call('GET', '/personalization')).body;
	assert.equal(view['state'], 'none');
	assert.equal(view['paragraph'], null);
	assert.equal(existsSync(statePath()), false);
	assert.equal(stub.count('read'), reads);
});

for (const factsWritable of [true, false]) {
	test(`storage failure stops serving when the state cannot be redacted and the facts file is ${factsWritable ? 'writable' : 'read-only'}`, async () => {
		const root = join(dir, 'recovery');
		const factsPath = join(root, 'current');
		const patch = { OA_FACTS_PATH: factsPath };
		const service = await start(patch);
		const { permission } = await connect(service);
		const stale = fileText();
		const facts = readFileSync(factsPath);
		const reads = stub.count('read');
		stub.revoke(permission);
		chmodSync(statePath(), 0o400);
		chmodSync(factsPath, factsWritable ? 0o600 : 0o400);
		chmodSync(root, 0o500);
		chmodSync(dir, 0o500);
		try {
			assert.equal((await service.call('POST', '/sync')).status, 500);
			assert.equal((await service.call('GET', '/personalization')).status, 500);
			assert.equal(fileText(), stale);
			assert.equal(stub.count('read'), reads);
			if (!factsWritable) {
				assert.deepEqual(readFileSync(factsPath), facts);
				return;
			}
			await stopLatest();
			await expectRecoveryRefusal(patch);
		} finally {
			chmodSync(dir, 0o700);
			chmodSync(root, 0o700);
			chmodSync(factsPath, 0o600);
			chmodSync(statePath(), 0o600);
		}
		const restarted = await start(patch);
		const view = (await restarted.call('GET', '/personalization')).body;
		assert.equal(view['state'], 'none');
		assert.equal(view['paragraph'], null);
		assert.equal(existsSync(statePath()), false);
		assert.equal(stub.count('read'), reads);
	});
}

test('an origin that is neither HTTPS nor loopback leaves the agent ready, and nothing is sent', async () => {
	const service = await start({}, 'http://personal-agent.invalid:8787');
	assert.deepEqual((await service.call('POST', '/connect')).body, { outcome: 'unreachable' });
	assert.deepEqual((await service.call('POST', '/sync')).body, { outcome: 'not-connected' });
	assert.deepEqual(stub.seen, []);
});

test('the text leaves the state file within one second of a useBy that passes with no call', async () => {
	const service = await start({ OA_STOP_WITHIN_SECONDS: '1' });
	await connect(service);
	assert.equal(fileText().includes(FIRST_TEXT), true);
	const useBy = Date.parse(String((await service.call('GET', '/personalization')).body['useBy']));
	// The real clock: this one has to wait for a real useBy. It ends as soon as the text is gone.
	assert.equal(await eventually(() => !fileText().includes(FIRST_TEXT)), true);
	assert.ok(Date.now() <= useBy + 1000, `the text was still in the file ${Date.now() - useBy} ms after its useBy`);
	assert.equal((await service.call('GET', '/personalization')).body['state'], 'expired');
});

test('decideBy ends an attempt with no call needed', async () => {
	await stub.close();
	stub = await startStub({ now: Date.now, companies: ['bento'], decideWithinMs: 500 });
	const service = await start();
	await service.call('POST', '/connect');
	assert.equal((await service.call('GET', '/personalization')).body['attempt'], 'open');
	// The real clock again. The attempt ends by itself, and the wait ends as soon as it has.
	assert.equal(await eventually(async () => (await service.call('GET', '/personalization')).body['attempt'] === 'none'), true);
});

test('a read that hangs is given up within 3 seconds, and the state is kept', async () => {
	const service = await start();
	await connect(service);
	stub.fault('read', { kind: 'hang' });
	const started = Date.now();
	assert.deepEqual((await service.call('POST', '/sync')).body, { outcome: 'unreachable' });
	const took = Date.now() - started;
	assert.ok(took >= 2500 && took < 3800, `took ${took} ms`);
	assert.equal((await service.call('GET', '/personalization')).body['state'], 'active');
});

test('it exits within one second of SIGTERM and drops a request under way', async () => {
	const service = await start();
	await connect(service);
	stub.fault('read', { kind: 'hang' });
	const reads = stub.count('read');
	const pending = service.call('POST', '/sync').catch(() => undefined);
	assert.equal(await eventually(() => stub.count('read') > reads), true);
	const ended = await service.stop();
	running.length = 0;
	await pending;
	assert.ok(ended.inMs < 1000, `exited in ${ended.inMs} ms`);
	assert.equal(fileText().includes(FIRST_TEXT), true);
});

test('a missing variable stops the agent with an error', () => {
	const result = spawnSync('node', [MAIN], { cwd: dir, env: { PATH: process.env['PATH'] ?? '' }, encoding: 'utf8', timeout: 5000 });
	assert.equal(result.status, 2);
	assert.match(result.stderr, /OA_PERSONAL_AGENT_URL/);
});

test('other paths and methods are refused', async () => {
	const service = await start();
	const missing = await fetch(`${service.base}/nowhere`);
	assert.equal(missing.status, 404);
	assert.equal(missing.headers.get('content-type'), 'text/html; charset=utf-8');
	assert.equal((await service.call('GET', '/sync')).status, 405);
	assert.equal((await service.call('POST', '/personalization')).status, 405);
});

test('with the eight OA_ variables alone, the pages answer 200 from another working directory', async () => {
	const service = await start();
	for (const path of ['/', '/settings', '/bento.css']) {
		const reply = await fetch(`${service.base}${path}`);
		assert.equal(reply.status, 200, path);
		await reply.text();
	}
	assert.deepEqual(stub.seen, []);
});

test('a hostile value in OA_PERSONAL_AGENT_URL is refused and never reaches a link or a header', async () => {
	const service = await start({}, 'javascript:alert(1)');
	assert.deepEqual((await service.call('POST', '/connect')).body, { outcome: 'unreachable' });
	const page = await (await fetch(`${service.base}/settings`)).text();
	assert.equal(page.includes('javascript:'), false);
	const spaced = await start({}, `${stub.origin}\r\nx-injected: 1`);
	assert.deepEqual((await spaced.call('POST', '/connect')).body, { outcome: 'unreachable' });
	assert.deepEqual(stub.seen, []);
});

async function withOffsetStub(decideWithinMs = 60_000): Promise<{ file: string; shift: (seconds: number) => void }> {
	const file = join(dir, 'offset');
	const moved = { seconds: 0 };
	await stub.close();
	stub = await startStub({ now: () => Date.now() + moved.seconds * 1000, companies: ['bento'], decideWithinMs });
	return {
		file,
		shift(seconds) {
			moved.seconds = seconds;
			writeFileSync(file, `${seconds}\n`);
		},
	};
}

async function eventually(condition: () => boolean | Promise<boolean>, ms = 2000): Promise<boolean> {
	const end = Date.now() + ms;
	while (Date.now() < end) {
		if (await condition()) return true;
		await new Promise((resolve) => setTimeout(resolve, 25));
	}
	return condition();
}

test('moving the offset file past a useBy deletes the text within two seconds, with no read and no call', async () => {
	const clock = await withOffsetStub();
	const service = await start({ BENTO_CLOCK_OFFSET_FILE: clock.file });
	await connect(service);
	assert.equal(fileText().includes(FIRST_TEXT), true);
	const reads = stub.count('read');
	clock.shift(86_401);
	assert.equal(await eventually(() => !fileText().includes(FIRST_TEXT)), true);
	assert.equal(stub.count('read'), reads);
	assert.equal((await service.call('GET', '/personalization')).body['state'], 'expired');
});

test('moving the offset file past decideBy ends the attempt within two seconds', async () => {
	const clock = await withOffsetStub(60_000);
	const service = await start({ BENTO_CLOCK_OFFSET_FILE: clock.file });
	await service.call('POST', '/connect');
	const waiting = await (await fetch(`${service.base}/settings`)).text();
	assert.ok(waiting.includes('Waiting for your answer'));
	clock.shift(61);
	assert.equal(await eventually(async () => (await (await fetch(`${service.base}/settings`)).text()).includes('Not personalized')), true);
	assert.equal((await service.call('GET', '/personalization')).body['attempt'], 'none');
});

test('a file that is not a number adds nothing, and the clock is the real one', async () => {
	const file = join(dir, 'offset');
	writeFileSync(file, 'tomorrow');
	const service = await start({ BENTO_CLOCK_OFFSET_FILE: file });
	await connect(service);
	assert.equal((await service.call('GET', '/personalization')).body['state'], 'active');
});

test('with the scheduler off, nothing is sent when the useBy of an answer passes', async () => {
	const clock = await withOffsetStub();
	const service = await start({ BENTO_CLOCK_OFFSET_FILE: clock.file, OA_STOP_WITHIN_SECONDS: '2' });
	await connect(service);
	const sent = stub.seen.length;
	clock.shift(3600);
	assert.equal(await eventually(async () => (await service.call('GET', '/personalization')).body['state'] === 'expired'), true);
	assert.equal(stub.seen.length, sent);
});

test('with the scheduler on and the offset file moved, the next read goes out at half the time to useBy and not before', async () => {
	const clock = await withOffsetStub();
	const service = await start({
		BENTO_SCHEDULER: 'on',
		BENTO_CLOCK_OFFSET_FILE: clock.file,
		OA_STOP_WITHIN_SECONDS: '1000',
	});
	await connect(service);
	assert.equal(stub.count('read'), 1);
	clock.shift(480);
	await new Promise((resolve) => setTimeout(resolve, 1200));
	assert.equal(stub.count('read'), 1);
	clock.shift(502);
	assert.equal(await eventually(() => stub.count('read') === 2), true);
	assert.match(stub.seen.at(-1)?.path ?? '', /\?received=1$/);
	assert.equal((await service.call('GET', '/personalization')).body['state'], 'active');
});

test('with the scheduler on, a connection whose first read was not answered finishes with the browser closed', async () => {
	const service = await start({ BENTO_SCHEDULER: 'on' });
	await service.call('POST', '/connect');
	const handle = stub.handles.at(-1) ?? '';
	const { query } = stub.approve(handle, { mode: 'keepCurrent', text: FIRST_TEXT });
	stub.fault('read', { kind: 'status', status: 503 });
	assert.deepEqual((await service.call('GET', `/return?${query}`)).body, { outcome: 'waiting' });
	assert.equal(await eventually(async () => (await service.call('GET', '/personalization')).body['state'] === 'active', 3000), true);
	assert.equal(stub.count('read'), 2);
});

test('goTo starts with OA_PERSONAL_AGENT_URL exactly as given, capital letters included', async () => {
	const given = stub.origin.replace('http://', 'HTTP://');
	const service = await start({}, given);
	const started = await service.call('POST', '/connect');
	assert.deepEqual(started.body, { outcome: 'started', goTo: `${given}/openangel/connect/${stub.handles[0]}` });
	const app = await fetch(`${service.base}/settings`, { headers: { cookie: service.cookie.value ?? '' } });
	assert.ok((await app.text()).includes(`href="${given}/openangel/connect/${stub.handles[0]}"`));
});
