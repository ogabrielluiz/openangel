import assert from 'node:assert/strict';
import { chmodSync, existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, test } from 'node:test';
import { parseOrigin } from '../src/config.ts';
import { createClient } from '../src/client.ts';
import { isLine, parseAnswer } from '../src/parse.ts';
import { createStore } from '../src/store.ts';
import type { Permission } from '../src/model.ts';
import { parseInstant } from '../src/time.ts';
import { FIRST_TEXT, SECOND_TEXT, world } from '../support/world.ts';
import type { World } from '../support/world.ts';
import { recordedBody, withAnswer } from '../support/wire.ts';

let w: World;

beforeEach(async () => {
	w = await world();
});

afterEach(() => w.cleanup());

const fileHolds = (text: string) => w.stateFile()?.includes(text) ?? false;

async function until(condition: () => boolean, ms = 1500): Promise<boolean> {
	const end = Date.now() + ms;
	while (Date.now() < end) {
		if (condition()) return true;
		await new Promise((resolve) => setTimeout(resolve, 20));
	}
	return condition();
}

describe('review 1: a time has at most three digits after the seconds', () => {
	test('one, two or three digits are a time and four are not', () => {
		const base = Date.parse('2026-12-02T12:00:05Z');
		assert.equal(parseInstant('2026-12-02T12:00:05.1Z'), base + 100);
		assert.equal(parseInstant('2026-12-02T12:00:05.12Z'), base + 120);
		assert.equal(parseInstant('2026-12-02T12:00:05.123Z'), base + 123);
		for (const text of ['2026-12-02T12:00:05.1234Z', '2026-12-02T12:00:05.000000Z', '2026-12-02T12:00:05.0004Z']) {
			assert.equal(parseInstant(text), undefined, text);
		}
	});

	test('a read whose useBy has four digits gives no usable response and changes nothing', async () => {
		await w.connected();
		const held = await w.agent.personalization();
		const body = withAnswer(recordedBody('bento-first-read'), { useBy: '2026-12-02T12:00:05.1234Z' });
		w.stub.fault('read', { kind: 'json', body });
		assert.equal((await w.agent.sync()).outcome, 'unreachable');
		assert.deepEqual(await w.agent.personalization(), held);
	});
});

describe('review 2: nothing is sent after decideBy', () => {
	test('a first read answered 401 just before decideBy gets no new token and no second read', async () => {
		const { handle, session } = await w.connect();
		const { query } = w.stub.approve(handle, { mode: 'keepCurrent', text: FIRST_TEXT });
		w.stub.fault('read', {
			kind: 'effect',
			run: () => w.clock.set('2026-12-01T12:15:00Z'),
			then: { kind: 'status', status: 401 },
		});
		const tokens = w.stub.count('token');
		assert.equal((await w.agent.handleReturn([session], query)).outcome, 'ignored');
		assert.equal(w.stub.count('read'), 1);
		assert.equal(w.stub.count('token'), tokens);
		assert.equal((await w.agent.personalization()).state, 'none');
		assert.equal(w.stateFile(), null);
	});

	test('a sync whose first read is answered 401 after decideBy sends nothing more either', async () => {
		const { handle, session } = await w.connect();
		const { query } = w.stub.approve(handle, { mode: 'keepCurrent', text: FIRST_TEXT });
		w.stub.fault('read', { kind: 'status', status: 500 });
		assert.equal((await w.agent.handleReturn([session], query)).outcome, 'waiting');
		w.clock.advance(1000);
		w.stub.fault('read', {
			kind: 'effect',
			run: () => w.clock.set('2026-12-01T12:15:00Z'),
			then: { kind: 'status', status: 401 },
		});
		const tokens = w.stub.count('token');
		assert.equal((await w.agent.sync()).outcome, 'unreachable');
		assert.equal(w.stub.count('read'), 2);
		assert.equal(w.stub.count('token'), tokens);
	});
});

describe('review 3: a failed save keeps the facts and loses the text', () => {
	let dir = '';
	const TEXT = 'I like Thai curries and noodle soups for lunch.';
	const active: Permission = {
		id: 'p_1',
		held: { kind: 'active', text: TEXT, version: 2, useBy: Date.parse('2026-12-02T12:00:00Z') },
		received: 2,
	};

	beforeEach(() => {
		dir = mkdtempSync(join(tmpdir(), 'oa-failed-save-'));
	});

	afterEach(() => {
		chmodSync(dir, 0o700);
		rmSync(dir, { recursive: true, force: true });
	});

	const path = () => join(dir, 'state.json');
	const warn = () => undefined;

	test('a restart knows the id, that the permission is over, and the highest version, and holds no text', async () => {
		const store = createStore(path(), warn);
		await store.save(active);
		chmodSync(dir, 0o500);
		const revoked: Permission = { id: 'p_1', held: { kind: 'revoked' }, received: 7 };
		await assert.rejects(store.save(revoked));
		chmodSync(dir, 0o700);
		assert.equal(readFileSync(path(), 'utf8').includes(TEXT), false);
		assert.deepEqual(await createStore(path(), warn).load(), revoked);
	});

	test('a text that could not be saved leaves neither itself nor the text it replaced in the file', async () => {
		const store = createStore(path(), warn);
		await store.save(active);
		chmodSync(dir, 0o500);
		const next: Permission = {
			...active,
			held: { kind: 'active', text: 'A different text.', version: 3, useBy: Date.parse('2026-12-02T12:00:00Z') },
			received: 3,
		};
		await assert.rejects(store.save(next));
		chmodSync(dir, 0o700);
		const left = existsSync(path()) ? readFileSync(path(), 'utf8') : '';
		assert.equal(left.includes(TEXT) || left.includes('A different text.'), false);
		const loaded = await createStore(path(), warn).load();
		assert.equal(loaded?.id, 'p_1');
		assert.equal(loaded?.received, 3);
		assert.deepEqual(loaded?.held, { kind: 'expired', over: false });
	});
});

describe('review 4: a sync whose attempt ended a moment ago answers by what is held', () => {
	const DECIDE_BY = '2026-12-01T12:15:00Z';
	const AFTER = '2026-12-01T12:15:01Z';

	/** A revoked permission is held, and an attempt waits for its first read, which got no usable response. */
	async function waitingAgain(sleeps: 'advance' | 'wait', returnedAt?: string): Promise<void> {
		await w.cleanup();
		w = await world({ sleeps });
		const { permission } = await w.connected();
		w.stub.revoke(permission);
		assert.equal((await w.agent.sync()).outcome, 'revoked');
		const { handle, session } = await w.connect();
		const { query } = w.stub.approve(handle, { mode: 'keepCurrent', text: FIRST_TEXT });
		w.stub.fault('read', { kind: 'status', status: 500 });
		if (returnedAt !== undefined) w.clock.set(returnedAt);
		assert.equal((await w.agent.handleReturn([session], query)).outcome, 'waiting');
	}

	test('decideBy came before the sync: it goes by what else is held', async () => {
		await waitingAgain('advance');
		w.clock.set(AFTER);
		assert.equal((await w.agent.sync()).outcome, 'revoked');
	});

	test('decideBy comes while the sync waits out the pause before the first read', async () => {
		await waitingAgain('wait', '2026-12-01T12:14:59.500Z');
		const reads = w.stub.count('read');
		const sync = w.agent.sync();
		assert.equal(await until(() => w.clock.sleeping() > 0), true);
		w.clock.set(AFTER);
		assert.equal((await sync).outcome, 'unreachable');
		assert.equal(w.stub.count('read'), reads);
	});

	test('decideBy comes while the new token is being fetched after a 401: the same read is not sent again', async () => {
		await waitingAgain('advance');
		w.clock.set('2026-12-01T12:14:50Z');
		w.stub.expireTokens();
		w.stub.fault('token', { kind: 'effect', run: () => w.clock.set(AFTER) });
		const reads = w.stub.count('read');
		assert.equal((await w.agent.sync()).outcome, 'unreachable');
		assert.equal(w.stub.count('read'), reads + 1);
	});

	test('decideBy comes while the first read is under way, and the reply is dropped', async () => {
		await waitingAgain('advance');
		w.clock.set('2026-12-01T12:14:50Z');
		w.stub.fault('read', { kind: 'effect', run: () => w.clock.set(AFTER), then: { kind: 'status', status: 500 } });
		assert.equal((await w.agent.sync()).outcome, 'unreachable');
		assert.equal((await w.agent.view()).attempt.kind, 'none');
		assert.equal((await w.agent.sync()).outcome, 'revoked');
		assert.equal(DECIDE_BY < AFTER, true);
	});
});

describe('review 5: a text with half of a surrogate pair is refused', () => {
	test('isLine and parseAnswer refuse it, and a whole pair stays', () => {
		for (const text of ['a\uD800b', '\uDC00', 'x\uD83D', '\uDE00\uD83D']) assert.equal(isLine(text, 1000), false, JSON.stringify(text));
		assert.equal(isLine('a\u{1F35C}b', 1000), true);
		const useBy = '2026-12-02T12:00:05Z';
		assert.equal(parseAnswer({ text: 'a\uD800b', version: 1, useBy }).ok, false);
		assert.equal(parseAnswer({ text: 'a\u{1F35C}b', version: 1, useBy }).ok, true);
	});

	test('a read that carries one gives no usable response', async () => {
		const { permission } = await w.connected();
		w.stub.revise(permission, SECOND_TEXT);
		w.stub.fault('read', {
			kind: 'raw',
			body: '{"status":"active","question":"q","purpose":"p","askBy":null,"answer":{"text":"a\\ud800b","version":2,"useBy":"2026-12-02T12:00:05Z"}}',
		});
		assert.equal((await w.agent.sync()).outcome, 'unreachable');
		assert.equal((await w.agent.personalization()).paragraph, FIRST_TEXT);
	});
});

describe('review 6: goTo starts with the variable exactly as given', () => {
	test('capitals and a default port are kept', () => {
		for (const given of ['HTTP://127.0.0.1:8787', 'http://127.0.0.1:80', 'http://127.0.0.1', 'https://Personal-Agent.example']) {
			const subject = createClient({
				origin: parseOrigin(given),
				clientId: 'c',
				clientSecret: 's',
				account: 'a',
				lastsSeconds: 60,
				stopWithinSeconds: 60,
				asking: { question: 'q', purpose: 'p' },
				timeoutMs: 100,
				clock: w.clock,
			});
			assert.equal(subject.connectUrl('r_1'), `${given}/openangel/connect/r_1`);
		}
	});
});

describe('review 7: one clock', () => {
	test('moving the clock past a useBy deletes the text with no call', async () => {
		await w.cleanup();
		w = await world({ stopWithinSeconds: 60 });
		await w.connected();
		assert.equal(fileHolds(FIRST_TEXT), true);
		w.clock.set('2026-12-01T12:01:00Z');
		// Closing waits for the save the clock started, and settles nothing itself.
		await w.agent.close();
		assert.equal(fileHolds(FIRST_TEXT), false);
		assert.equal((await w.agent.personalization()).state, 'expired');
	});

	test('moving the clock past decideBy ends the attempt with no call, and tells whoever listens', async () => {
		await w.connect();
		let told = 0;
		w.agent.subscribe(() => (told += 1));
		w.clock.set('2026-12-01T12:14:59Z');
		assert.equal(told, 0);
		w.clock.set('2026-12-01T12:15:00Z');
		assert.equal(told > 0, true);
		assert.equal((await w.agent.view()).attempt.kind, 'none');
		assert.equal((await w.agent.personalization()).attempt, 'none');
	});

	test('moving the clock past a useBy tells whoever listens, and a listener can stop listening', async () => {
		await w.cleanup();
		w = await world({ stopWithinSeconds: 60 });
		await w.connected();
		let told = 0;
		const stop = w.agent.subscribe(() => (told += 1));
		w.clock.set('2026-12-01T12:01:00Z');
		assert.equal(told > 0, true);
		const seen = told;
		stop();
		await w.agent.sync();
		assert.equal(told, seen);
	});
});
