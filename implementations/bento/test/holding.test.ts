import assert from 'node:assert/strict';
import { afterEach, beforeEach, describe, test } from 'node:test';
import { FIRST_TEXT, SECOND_TEXT, world } from '../support/world.ts';
import type { World, WorldOptions } from '../support/world.ts';
import { recordedBody, withAnswer } from '../support/wire.ts';
import type { Fault } from '../support/stub.ts';

let w: World;

async function fresh(options: WorldOptions = {}): Promise<void> {
	await w?.cleanup();
	w = await world(options);
}

beforeEach(() => fresh());
afterEach(() => w.cleanup());

const personalization = () => w.agent.personalization();
const outcome = async () => (await w.agent.sync()).outcome;
const lastRead = () => w.stub.seen.filter((entry) => entry.method === 'GET').at(-1)?.path ?? '';
const fileHolds = (text: string) => w.stateFile()?.includes(text) ?? false;

function recordedRead(patch: Record<string, unknown>): Fault {
	return { kind: 'json', body: withAnswer(recordedBody('bento-first-read'), patch) };
}

describe('the table under "Holding an answer"', () => {
	test('row 1: a read that returns an answer keeps text, version, and useBy, and reports updated or unchanged', async () => {
		const { permission } = await w.connected();
		assert.equal(fileHolds(FIRST_TEXT), true);
		assert.equal(await outcome(), 'unchanged');
		w.stub.revise(permission, SECOND_TEXT);
		assert.equal(await outcome(), 'updated');
		const held = await personalization();
		assert.deepEqual([held.state, held.paragraph, held.version], ['active', SECOND_TEXT, 2]);
		assert.equal(fileHolds(SECOND_TEXT), true);
		assert.equal(fileHolds(FIRST_TEXT), false);
		assert.equal(await outcome(), 'unchanged');
	});

	test('row 1: each read carries a new useBy that is the time of the read plus stopWithinSeconds', async () => {
		await fresh({ stopWithinSeconds: 60 });
		await w.connected();
		assert.equal((await personalization()).useBy, '2026-12-01T12:01:00Z');
		w.clock.advance(30_000);
		assert.equal(await outcome(), 'unchanged');
		assert.equal((await personalization()).useBy, '2026-12-01T12:01:30Z');
	});

	test('row 2: active with no answer clears the answer at once, before its useBy', async () => {
		const { permission } = await w.connected();
		w.stub.setAside(permission);
		assert.equal(await outcome(), 'cleared');
		assert.deepEqual(await personalization(), { attempt: 'none', state: 'cleared', paragraph: null, version: null, useBy: null });
		assert.equal(fileHolds(FIRST_TEXT), false);
		assert.equal(await outcome(), 'cleared');
		w.stub.revise(permission, SECOND_TEXT);
		assert.equal(await outcome(), 'updated');
		assert.equal((await personalization()).state, 'active');
	});

	test('row 3: revoked deletes the answer, and the permission is never read again', async () => {
		const { permission } = await w.connected();
		w.stub.revoke(permission);
		assert.equal(await outcome(), 'revoked');
		assert.equal((await personalization()).state, 'revoked');
		assert.equal(fileHolds(FIRST_TEXT), false);
		const before = w.stub.seen.length;
		for (let i = 0; i < 3; i += 1) assert.equal(await outcome(), 'revoked');
		assert.equal(w.stub.seen.length, before);
	});

	test('row 4: an expired permission deletes the answer, and the permission is never read again', async () => {
		await fresh({ lastsSeconds: 60, stopWithinSeconds: 15 });
		await w.connected('shareOnce');
		assert.equal((await personalization()).useBy, '2026-12-01T12:00:15Z');
		w.clock.set('2026-12-01T12:00:10Z');
		assert.equal(await outcome(), 'unchanged');
		assert.equal((await personalization()).useBy, '2026-12-01T12:00:25Z');
		w.clock.set('2026-12-01T12:01:00Z');
		assert.equal((await personalization()).state, 'expired');
		assert.equal(fileHolds(FIRST_TEXT), false);
		assert.equal(await outcome(), 'permission-expired');
		const before = w.stub.seen.length;
		assert.equal(await outcome(), 'permission-expired');
		assert.equal(w.stub.seen.length, before);
	});

	test('row 4: a read that says expired deletes an answer whose useBy has not come on our clock', async () => {
		await w.connected();
		w.stub.fault('read', { kind: 'json', body: { status: 'expired', answer: null, askBy: '2026-12-01T12:00:01Z', question: 'q', purpose: 'p' } });
		assert.equal(await outcome(), 'permission-expired');
		assert.equal((await personalization()).state, 'expired');
		assert.equal(fileHolds(FIRST_TEXT), false);
		const before = w.stub.seen.length;
		assert.equal(await outcome(), 'permission-expired');
		assert.equal(w.stub.seen.length, before);
	});

	test('row 3: a read that says revoked settles the read whatever else the body holds', async () => {
		await w.connected();
		w.stub.fault('read', { kind: 'json', body: { status: 'revoked' } });
		assert.equal(await outcome(), 'revoked');
		assert.equal(fileHolds(FIRST_TEXT), false);
	});

	test('row 4: the use time of a share-once answer is never later than askBy', async () => {
		await fresh({ lastsSeconds: 60, stopWithinSeconds: 3600 });
		await w.connected('shareOnce');
		assert.equal((await personalization()).useBy, '2026-12-01T12:01:00Z');
	});

	test('row 5: an answer that reaches its useBy while the agent is idle is expired, and its text leaves the file', async () => {
		await fresh({ stopWithinSeconds: 60 });
		await w.connected();
		w.clock.set('2026-12-01T12:00:59.999Z');
		assert.equal((await personalization()).state, 'active');
		assert.equal(fileHolds(FIRST_TEXT), true);
		w.clock.set('2026-12-01T12:01:00Z');
		assert.deepEqual(await personalization(), { attempt: 'none', state: 'expired', paragraph: null, version: null, useBy: null });
		assert.equal(fileHolds(FIRST_TEXT), false);
		assert.equal(await outcome(), 'updated');
		assert.equal((await personalization()).state, 'active');
	});

	test('row 5: the state expired is reached by the clock whichever call comes first', async () => {
		await fresh({ stopWithinSeconds: 60 });
		await w.connected();
		w.clock.set('2026-12-01T12:05:00Z');
		assert.equal(await outcome(), 'updated');
		assert.equal((await personalization()).useBy, '2026-12-01T12:06:00Z');
	});

	test('row 6: no usable response leaves the answer, which stays usable until its useBy', async () => {
		await fresh({ stopWithinSeconds: 60 });
		await w.connected();
		const held = await personalization();
		const file = w.stateFile();
		const faults: Fault[] = [
			{ kind: 'hang' }, { kind: 'status', status: 404 }, { kind: 'status', status: 429 }, { kind: 'status', status: 500 },
			{ kind: 'redirect', location: 'http://127.0.0.1:9/' }, { kind: 'raw', body: 'not json' },
			{ kind: 'json', body: { status: 'paused' } }, { kind: 'json', body: [] },
			recordedRead({ version: 0 }), recordedRead({ text: 'a\nb' }), recordedRead({ useBy: '2026-12-02T12:00:05+00:00' }),
		];
		for (const fault of faults) {
			w.stub.fault('read', fault);
			assert.equal(await outcome(), 'unreachable', JSON.stringify(fault));
			assert.deepEqual(await personalization(), held);
			assert.equal(w.stateFile(), file);
		}
		w.stub.fault('read', { kind: 'status', status: 401 });
		w.stub.fault('read', { kind: 'status', status: 401 });
		assert.equal(await outcome(), 'unreachable');
		assert.deepEqual(await personalization(), held);
		w.clock.set('2026-12-01T12:00:59Z');
		assert.equal((await personalization()).state, 'active');
		w.clock.set('2026-12-01T12:01:00Z');
		assert.equal((await personalization()).state, 'expired');
	});

	test('row 6: a refused token request is no usable response', async () => {
		await w.connected();
		w.clock.set('2026-12-01T13:00:00Z');
		w.stub.fault('token', { kind: 'status', status: 500 });
		assert.equal(await outcome(), 'unreachable');
		assert.equal((await personalization()).paragraph, FIRST_TEXT);
		assert.equal(fileHolds(FIRST_TEXT), true);
	});

	test('a 200 that breaks the contract is ignored whole, its useBy included', async () => {
		const { permission } = await w.connected();
		w.stub.revise(permission, SECOND_TEXT);
		assert.equal(await outcome(), 'updated');
		const held = await personalization();
		w.stub.fault('read', recordedRead({ version: 1, useBy: '2027-01-01T00:00:00Z' }));
		assert.equal(await outcome(), 'unreachable');
		w.stub.fault('read', recordedRead({ version: 2, text: 'something else', useBy: '2027-01-01T00:00:00Z' }));
		assert.equal(await outcome(), 'unreachable');
		assert.deepEqual(await personalization(), held);
	});

	test('a read that is not the first and gets 404 is no usable response, and the agent reads again at the next sync', async () => {
		await w.connected();
		w.stub.fault('read', { kind: 'status', status: 404 });
		assert.equal(await outcome(), 'unreachable');
		assert.equal(await outcome(), 'unchanged');
	});

	test('an answer that arrives past its useBy is reported by its version, held as expired, and never written', async () => {
		const { permission } = await w.connected();
		w.stub.revise(permission, SECOND_TEXT);
		w.stub.fault('read', recordedRead({ text: 'late text', version: 5, useBy: '2026-12-01T11:59:59Z' }));
		assert.equal(await outcome(), 'updated');
		assert.equal((await personalization()).state, 'expired');
		assert.equal(fileHolds('late text'), false);
		assert.equal(fileHolds(FIRST_TEXT), false);
		assert.equal(await outcome(), 'updated');
		assert.match(lastRead(), /\?received=5$/);
	});

	test('a read that carries the same version after the answer was deleted reports updated', async () => {
		const { permission } = await w.connected();
		w.stub.setAside(permission);
		assert.equal(await outcome(), 'cleared');
		w.stub.revise(permission, FIRST_TEXT);
		assert.equal(await outcome(), 'updated');
	});
});

describe('received', () => {
	test('it is 0 before any version was kept, and follows the highest version kept', async () => {
		const { permission } = await w.connected();
		assert.equal(await outcome(), 'unchanged');
		assert.match(lastRead(), /\?received=1$/);
		w.stub.revise(permission, SECOND_TEXT);
		await w.agent.sync();
		await w.agent.sync();
		assert.match(lastRead(), /\?received=2$/);
	});

	test('0 is sent when the first read returned no answer', async () => {
		const { handle, session } = await w.connect();
		const { query, permission: id } = w.stub.approve(handle, { mode: 'keepCurrent', text: FIRST_TEXT });
		w.stub.setAside(id);
		assert.equal((await w.agent.handleReturn([session], query)).outcome, 'connected');
		assert.equal((await personalization()).state, 'cleared');
		await w.agent.sync();
		assert.match(lastRead(), /\?received=0$/);
	});

	test('it survives a restart and the deletion of the text', async () => {
		const { permission } = await w.connected();
		w.stub.revise(permission, SECOND_TEXT);
		await w.agent.sync();
		w.stub.setAside(permission);
		assert.equal(await outcome(), 'cleared');
		await w.restart();
		assert.equal((await personalization()).state, 'cleared');
		assert.equal(await outcome(), 'cleared');
		assert.match(lastRead(), /\?received=2$/);
		w.clock.advance(1000);
		w.stub.revise(permission, 'A third text.');
		assert.equal(await outcome(), 'updated');
		await w.agent.sync();
		assert.match(lastRead(), /\?received=3$/);
	});
});

describe('a restart', () => {
	test('the same state file gives the same state', async () => {
		await w.connected();
		const before = await personalization();
		const file = w.stateFile();
		await w.restart();
		assert.deepEqual(await personalization(), before);
		assert.equal(w.stateFile(), file);
		assert.equal(await outcome(), 'unchanged');
		assert.match(lastRead(), /\?received=1$/);
	});

	test('a revocation survives, and nothing more is sent', async () => {
		const { permission } = await w.connected();
		w.stub.revoke(permission);
		assert.equal(await outcome(), 'revoked');
		await w.restart();
		assert.equal((await personalization()).state, 'revoked');
		const before = w.stub.seen.length;
		assert.equal(await outcome(), 'revoked');
		assert.equal(w.stub.seen.length, before);
	});

	test('an expired permission survives, and nothing more is sent', async () => {
		await fresh({ lastsSeconds: 60 });
		await w.connected('shareOnce');
		w.clock.set('2026-12-01T12:02:00Z');
		assert.equal(await outcome(), 'permission-expired');
		await w.restart();
		const before = w.stub.seen.length;
		assert.equal(await outcome(), 'permission-expired');
		assert.equal(w.stub.seen.length, before);
	});

	test('an answer whose useBy passed while stopped is gone before the agent is ready again', async () => {
		await fresh({ stopWithinSeconds: 60 });
		await w.connected();
		await w.agent.close();
		w.clock.set('2026-12-01T12:10:00Z');
		await w.restart();
		assert.equal(fileHolds(FIRST_TEXT), false);
		assert.equal((await personalization()).state, 'expired');
		assert.equal(await outcome(), 'updated');
	});

	test('a state that no attempt ever filled is none, and a sync sends nothing', async () => {
		assert.deepEqual(await personalization(), { attempt: 'none', state: 'none', paragraph: null, version: null, useBy: null });
		assert.equal(await outcome(), 'not-connected');
		await w.restart();
		assert.equal(await outcome(), 'not-connected');
		assert.deepEqual(w.stub.seen, []);
	});
});

describe('reading', () => {
	test('one read at a time: a second sync waits for the first and then sends its own', async () => {
		await w.connected();
		let release = (): void => undefined;
		w.stub.fault('read', { kind: 'gate', open: new Promise<void>((resolve) => (release = resolve)) });
		const both = Promise.all([w.agent.sync(), w.agent.sync()]);
		release();
		const [first, second] = await both;
		assert.deepEqual([first.outcome, second.outcome], ['unchanged', 'unchanged']);
		assert.equal(w.stub.maxConcurrentReads(), 1);
		assert.equal(w.stub.count('read'), 3);
	});

	test('personalization answers while a read is under way', async () => {
		await w.connected();
		let release = (): void => undefined;
		w.stub.fault('read', { kind: 'gate', open: new Promise<void>((resolve) => (release = resolve)) });
		const reads = w.stub.count('read');
		const pending = w.agent.sync();
		for (let turns = 0; turns < 5000 && w.stub.count('read') === reads; turns += 1) await new Promise((resolve) => setImmediate(resolve));
		assert.equal(w.stub.count('read'), reads + 1);
		// The read is at the personal agent and has not been answered. The report does not wait for it.
		assert.equal((await personalization()).state, 'active');
		release();
		await pending;
	});

	test('the agent sends nothing until asked', async () => {
		await w.connected();
		const before = w.stub.seen.length;
		await personalization();
		w.clock.advance(1000);
		await personalization();
		assert.equal(w.stub.seen.length, before);
	});
});
