import assert from 'node:assert/strict';
import { afterEach, describe, test } from 'node:test';
import type { View } from '../../../sdks/typescript/src/core/agent.ts';
import { nextRead } from '../../../sdks/typescript/src/core/scheduler.ts';
import type { Rules } from '../../../sdks/typescript/src/core/scheduler.ts';
import { app } from '../support/app.ts';
import type { App, AppOptions } from '../support/app.ts';

const T0 = Date.parse('2026-12-01T12:00:00Z');
const RULES: Rules = { pauseMs: 60_000, stopWithinMs: 3_600_000, since: T0 };

function view(patch: Partial<View> = {}): View {
	return {
		now: T0,
		attempt: { kind: 'none' },
		permission: null,
		reads: { lastEndedAt: null, lastAnsweredAt: null, lastUsable: true, notFound: false },
		...patch,
	};
}

const holding = (useBy: number) => ({ id: 'p_1', held: { kind: 'active' as const, text: 't', version: 1, useBy }, received: 1 });

describe('when the next read is due', () => {
	test('while an answer is held: half the time from the last answered read to its useBy', () => {
		const reads = { lastEndedAt: T0, lastAnsweredAt: T0, lastUsable: true, notFound: false };
		assert.equal(nextRead(view({ permission: holding(T0 + 3_600_000), reads }), RULES), T0 + 1_800_000);
		const later = { lastEndedAt: T0 + 100_000, lastAnsweredAt: T0 + 100_000, lastUsable: true, notFound: false };
		assert.equal(nextRead(view({ permission: holding(T0 + 400_000), reads: later }), RULES), T0 + 250_000);
	});

	test('after a restart the last answered read is worked out from the useBy and the period asked for', () => {
		const now = T0 + 600_000;
		assert.equal(nextRead(view({ now, permission: holding(T0 + 3_600_000) }), RULES), T0 + 1_800_000);
		assert.equal(nextRead(view({ now: T0 + 3_000_000, permission: holding(T0 + 3_600_000) }), RULES), T0 + 1_800_000);
		assert.equal(nextRead(view({ now: T0, permission: holding(T0 + 9_000_000) }), RULES), T0 + 4_500_000);
	});

	test('with no answer held and a permission that is not over: the pause after the last read', () => {
		const reads = { lastEndedAt: T0 + 5000, lastAnsweredAt: T0 + 5000, lastUsable: true, notFound: false };
		assert.equal(nextRead(view({ permission: { id: 'p_1', held: { kind: 'cleared' }, received: 1 }, reads }), RULES), T0 + 65_000);
		assert.equal(nextRead(view({ permission: { id: 'p_1', held: { kind: 'expired', over: false }, received: 1 }, reads }), RULES), T0 + 65_000);
		assert.equal(nextRead(view({ permission: { id: 'p_1', held: { kind: 'cleared' }, received: 1 } }), RULES), T0 + 60_000);
	});

	test('when the last read gave no usable response: the pause, or half of what is left of the answer if that comes first', () => {
		const failed = { lastEndedAt: T0 + 10_000, lastAnsweredAt: T0, lastUsable: false, notFound: false };
		assert.equal(nextRead(view({ permission: holding(T0 + 3_600_000), reads: failed }), RULES), T0 + 70_000);
		assert.equal(nextRead(view({ permission: holding(T0 + 50_000), reads: failed }), RULES), T0 + 30_000);
		assert.equal(nextRead(view({ permission: { id: 'p_1', held: { kind: 'cleared' }, received: 0 }, reads: failed }), RULES), T0 + 70_000);
	});

	test('a first read that is waiting goes again one second after the last try, and never at or after decideBy', () => {
		const waiting = { kind: 'awaiting-first-read' as const, handle: 'r_1', permissionId: 'p_1', decideBy: T0 + 900_000 };
		assert.equal(nextRead(view({ attempt: { ...waiting, lastTryEndedAt: T0 + 2000 } }), RULES), T0 + 3000);
		assert.equal(nextRead(view({ attempt: { ...waiting, lastTryEndedAt: T0 + 899_000 } }), RULES), null);
		assert.equal(nextRead(view({ attempt: { ...waiting, lastTryEndedAt: null } }), RULES), null);
	});

	test('two reads are never closer than one second, whoever asked for the first', () => {
		const answered = { lastEndedAt: T0, lastAnsweredAt: T0, lastUsable: true, notFound: false };
		assert.equal(nextRead(view({ permission: holding(T0 + 1500), reads: answered }), RULES), T0 + 1000);
		const failed = { lastEndedAt: T0, lastAnsweredAt: null, lastUsable: false, notFound: false };
		assert.equal(nextRead(view({ permission: holding(T0 + 1200), reads: failed }), RULES), T0 + 1000);
		assert.equal(nextRead(view({ permission: holding(T0 + 4000), reads: answered }), RULES), T0 + 2000);
	});

	test('nothing: no permission, a permission that is over, or an attempt that waits for the browser', () => {
		assert.equal(nextRead(view(), RULES), null);
		for (const held of [{ kind: 'revoked' }, { kind: 'expired', over: true }] as const) {
			assert.equal(nextRead(view({ permission: { id: 'p_1', held, received: 3 } }), RULES), null);
		}
		const browser = { kind: 'awaiting-browser' as const, handle: 'r_1', decideBy: T0 + 900_000, session: 's', goTo: 'x' };
		assert.equal(nextRead(view({ attempt: browser, permission: { id: 'p_1', held: { kind: 'revoked' }, received: 3 } }), RULES), null);
		assert.equal(nextRead(view({ attempt: browser, permission: holding(T0 + 1000) }), RULES), null);
	});
});

let a: App;

async function start(options: AppOptions = {}): Promise<void> {
	await a?.cleanup();
	a = await app({ ...options, env: { BENTO_SCHEDULER: 'on', ...options.env } });
}

afterEach(() => a?.cleanup());

const reads = () => a.stub.count('read');

/** Connects, and waits for the scheduler to have planned its first read, so that moving the clock finds a timer to fire. */
async function connected(): Promise<{ permission: string }> {
	const result = await a.connected();
	await a.idle();
	return result;
}

/** Moves the clock, and waits for everything that moving it started. Nothing here waits for real time to pass. */
async function advance(ms: number): Promise<void> {
	a.clock.advance(ms);
	await a.idle();
}

const SECOND = 1000;
const HOUR = 3600 * SECOND;

describe('the scheduler reads again on its own', () => {
	test('the next read goes out when half the time to useBy has passed, and not before', async () => {
		await start();
		await connected();
		assert.equal(reads(), 1);
		await advance(12 * HOUR - SECOND);
		assert.equal(reads(), 1);
		await advance(SECOND);
		assert.equal(reads(), 2);
		await advance(12 * HOUR - SECOND);
		assert.equal(reads(), 2);
		await advance(SECOND);
		assert.equal(reads(), 3);
		assert.equal((await a.get('/settings')).text.includes('Personalized with your agent'), true);
	});

	test('a revoked permission is never read again', async () => {
		await start();
		const { permission } = await connected();
		a.stub.revoke(permission);
		await advance(12 * HOUR);
		assert.equal(reads(), 2);
		assert.equal(a.stateFile()?.includes('Thai'), false);
		await advance(1000 * HOUR);
		assert.equal(reads(), 2);
		assert.equal((await a.get('/settings')).text.includes('You stopped sharing'), true);
	});

	test('after a read with no usable response the next goes out after the pause', async () => {
		await start({ env: { BENTO_PAUSE_SECONDS: '30', OA_STOP_WITHIN_SECONDS: '100000' } });
		await connected();
		a.stub.fault('read', { kind: 'status', status: 500 });
		await advance(50_000 * SECOND);
		assert.equal(reads(), 2);
		assert.equal((await a.get('/settings')).text.includes('could not reach your agent just now'), true);
		await advance(29 * SECOND);
		assert.equal(reads(), 2);
		await advance(SECOND);
		assert.equal(reads(), 3);
		assert.equal((await a.get('/settings')).text.includes('could not reach your agent just now'), false);
	});

	test('a failed read leaves room for another before the answer runs out, even when the pause is longer', async () => {
		await start({ env: { BENTO_PAUSE_SECONDS: '60', OA_STOP_WITHIN_SECONDS: '100' } });
		await connected();
		a.stub.fault('read', { kind: 'status', status: 500 });
		await advance(50 * SECOND);
		assert.equal(reads(), 2);
		await advance(24 * SECOND);
		assert.equal(reads(), 2);
		await advance(SECOND);
		assert.equal(reads(), 3);
		assert.equal((await a.get('/settings')).text.includes('Personalized with your agent'), true);
	});

	test('a waiting first read is sent again, and the connection finishes with no browser request', async () => {
		await start();
		const { returnPath, handle } = await a.approve();
		a.stub.fault('read', { kind: 'status', status: 503 });
		await a.get(returnPath);
		await a.idle();
		assert.equal(reads(), 1);
		assert.equal((await a.get('/settings')).text.includes('Finishing the connection'), true);
		const requests = a.stub.seen.length;
		await advance(900);
		assert.equal(reads(), 1);
		await advance(100);
		assert.notEqual(a.stateFile(), null);
		assert.match(a.stub.seen.at(-1)?.path ?? '', new RegExp(`\\?request=${handle}$`));
		assert.equal(a.stub.seen.length, requests + 1);
		assert.equal((await a.get('/settings')).text.includes('Personalized with your agent'), true);
	});

	test('it reads nothing with no permission, while the browser has not come back, or from decideBy on', async () => {
		await start();
		await advance(1000 * HOUR);
		assert.deepEqual(a.stub.seen, []);
		const { returnPath } = await a.approve();
		const sent = a.stub.seen.length;
		await advance(10 * 60 * SECOND);
		assert.equal(a.stub.seen.length, sent);
		a.stub.fault('read', { kind: 'status', status: 503 });
		await a.get(returnPath);
		await a.idle();
		const tried = reads();
		await advance(15 * 60 * SECOND);
		assert.equal(reads(), tried);
		assert.equal((await a.get('/settings')).text.includes('Not personalized'), true);
	});

	test('a scheduled read and a person’s check are one read at a time', async () => {
		await start();
		await connected();
		let release = (): void => undefined;
		a.stub.fault('read', { kind: 'gate', open: new Promise<void>((resolve) => (release = resolve)) });
		a.clock.advance(12 * HOUR);
		assert.equal(await a.until(() => reads() === 2), true);
		const check = a.post('/settings/check');
		release();
		await check;
		await a.idle();
		assert.equal(reads(), 3);
		assert.equal(a.stub.maxConcurrentReads(), 1);
	});

	test('with the scheduler off, or anything but on, nothing is sent however far the clock moves', async () => {
		const settings: Record<string, string>[] = [{}, { BENTO_SCHEDULER: 'off' }, { BENTO_SCHEDULER: 'ON' }];
		for (const env of settings) {
			await a?.cleanup();
			a = await app({ env });
			await a.connected();
			const sent = a.stub.seen.length;
			await advance(1000 * HOUR);
			assert.equal(a.stub.seen.length, sent, JSON.stringify(env));
		}
	});
});
