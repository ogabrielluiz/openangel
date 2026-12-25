import assert from 'node:assert/strict';
import { afterEach, beforeEach, describe, test } from 'node:test';
import { world } from '../support/world.ts';
import type { World } from '../support/world.ts';
import { FIRST_TEXT } from '../support/world.ts';

let w: World;

beforeEach(async () => {
	w = await world();
});

afterEach(() => w.cleanup());

const reads = () => w.stub.count('read');
const attempt = async () => (await w.agent.personalization()).attempt;
const state = async () => (await w.agent.personalization()).state;

describe('POST /connect', () => {
	test('started: the personal agent answers 201, and goTo is the origin, the connect path, and the handle', async () => {
		const outcome = await w.agent.connect();
		assert.equal(outcome.outcome, 'started');
		assert.equal(outcome.outcome === 'started' && outcome.goTo, `${w.stub.origin}/openangel/connect/${w.stub.handles[0]}`);
		assert.equal(await attempt(), 'open');
		assert.equal(await state(), 'none');
	});

	test('unreachable: every way a request gets no usable response, and no attempt stays open', async () => {
		const faults = [
			{ kind: 'status', status: 400 }, { kind: 'status', status: 429 },
			{ kind: 'status', status: 500 }, { kind: 'hang' }, { kind: 'raw', body: 'nope' },
			{ kind: 'json', status: 201, body: { request: 'not a handle', decideBy: '2026-12-01T12:15:00Z' } },
			{ kind: 'json', status: 201, body: { request: 'r_1', decideBy: 'tomorrow' } },
			{ kind: 'json', status: 200, body: { request: 'r_1', decideBy: '2026-12-01T12:15:00Z' } },
		] as const;
		for (const fault of faults) {
			w.stub.fault('request', fault);
			const outcome = await w.agent.connect();
			assert.equal(outcome.outcome, 'unreachable', JSON.stringify(fault));
			assert.equal(await attempt(), 'none');
		}
		w.clock.advance(3600 * 1000);
		w.stub.fault('token', { kind: 'status', status: 500 });
		assert.equal((await w.agent.connect()).outcome, 'unreachable');
		w.stub.fault('request', { kind: 'status', status: 401 });
		w.stub.fault('request', { kind: 'status', status: 401 });
		assert.equal((await w.agent.connect()).outcome, 'unreachable');
	});

	test('a later connect drops the open attempt, even when it gets no usable response', async () => {
		const first = await w.connect();
		w.stub.fault('request', { kind: 'status', status: 429 });
		assert.equal((await w.agent.connect()).outcome, 'unreachable');
		assert.equal(await attempt(), 'none');
		const { query } = w.stub.approve(first.handle, { mode: 'keepCurrent', text: FIRST_TEXT });
		assert.equal((await w.agent.handleReturn([first.session], query)).outcome, 'ignored');
	});

	test('connected: a permission that is not over means nothing is sent and nothing is dropped', async () => {
		await w.connected();
		const before = w.stub.seen.length;
		assert.deepEqual(await w.agent.connect(), { outcome: 'connected' });
		assert.equal(w.stub.seen.length, before);
		assert.equal(await state(), 'active');
	});

	test('a permission that is over lets a new attempt start, and keeps its state until that attempt succeeds', async () => {
		const { permission } = await w.connected();
		w.stub.revoke(permission);
		assert.equal((await w.agent.sync()).outcome, 'revoked');
		const second = await w.approve('shareOnce', 'Another text.');
		assert.equal(await state(), 'revoked');
		assert.equal(await attempt(), 'open');
		const before = w.stub.seen.length;
		assert.equal((await w.agent.sync()).outcome, 'revoked');
		assert.equal(w.stub.seen.length, before);
		assert.equal((await w.agent.handleReturn([second.session], second.query)).outcome, 'connected');
		assert.equal((await w.agent.personalization()).paragraph, 'Another text.');
	});

	test('a 201 whose decideBy has already come is started, and the attempt is none at once', async () => {
		await w.cleanup();
		w = await world({ decideWithinMs: 0 });
		assert.equal((await w.agent.connect()).outcome, 'started');
		assert.equal(await attempt(), 'none');
	});
});

describe('GET /return', () => {
	async function started(): Promise<{ handle: string; session: string; permission: string; query: string }> {
		const { handle, session } = await w.connect();
		return { handle, session, ...w.stub.approve(handle, { mode: 'keepCurrent', text: FIRST_TEXT }) };
	}

	test('connected: a return in the session that holds the request makes the first read with request and ties the permission', async () => {
		const { handle, session, permission, query } = await started();
		assert.deepEqual(await w.agent.handleReturn([session], query), { outcome: 'connected' });
		assert.equal(w.stub.seen.at(-1)?.path, `/openangel/permissions/${permission}?request=${handle}`);
		assert.equal(await attempt(), 'none');
		assert.equal(await state(), 'active');
		assert.equal(w.stateFile()?.includes(FIRST_TEXT), true);
	});

	test('ignored: a return in another browser session does nothing and leaves the attempt as it was', async () => {
		const { session, query } = await started();
		for (const sessions of [[], ['session-0'], ['never-set'], ['']]) {
			assert.equal((await w.agent.handleReturn(sessions, query)).outcome, 'ignored');
			assert.equal(await attempt(), 'open');
		}
		assert.equal(reads(), 0);
		assert.equal((await w.agent.handleReturn(['stale', session], query)).outcome, 'connected');
	});

	test('ignored: a return with another handle does nothing', async () => {
		const { session, permission } = await started();
		for (const handle of ['r_other', 'r_AAAAAAAAAAc']) {
			assert.equal((await w.agent.handleReturn([session], w.stub.back(handle, permission))).outcome, 'ignored');
		}
		assert.equal(reads(), 0);
		assert.equal(await attempt(), 'open');
	});

	test('ignored: a return that does not name the agent that was asked, once and in its one form, does nothing', async () => {
		const { handle, session, permission, query } = await started();
		const iss = `iss=${encodeURIComponent(w.stub.origin)}`;
		const others = ['', 'iss', 'iss=', 'iss=https%3A%2F%2Fanother-agent.example', `${iss}%2F`, iss.replace('http', 'HTTP'), `${iss}&${iss}`];
		for (const other of others) {
			for (const decision of [`request=${handle}&permission=${permission}`, `request=${handle}`]) {
				assert.equal((await w.agent.handleReturn([session], `${other}&${decision}`)).outcome, 'ignored', `${other}&${decision}`);
				assert.equal(await attempt(), 'open');
			}
		}
		assert.equal(reads(), 0);
		assert.equal((await w.agent.handleReturn([session], query)).outcome, 'connected');
	});

	test('ignored: a second return is not acted on after success', async () => {
		const { session, query } = await started();
		assert.equal((await w.agent.handleReturn([session], query)).outcome, 'connected');
		assert.equal((await w.agent.handleReturn([session], query)).outcome, 'ignored');
		assert.equal(reads(), 1);
	});

	test('ignored: a second return is not acted on after a first read that was not answered', async () => {
		const { session, query } = await started();
		w.stub.fault('read', { kind: 'status', status: 503 });
		assert.equal((await w.agent.handleReturn([session], query)).outcome, 'waiting');
		assert.equal((await w.agent.handleReturn([session], query)).outcome, 'ignored');
		assert.equal(reads(), 1);
	});

	test('ignored: a member given twice or badly shaped, and the attempt stays open', async () => {
		const { handle, session, permission } = await started();
		const iss = `iss=${encodeURIComponent(w.stub.origin)}`;
		const bad = [
			`request=${handle}&request=${handle}&permission=${permission}`,
			`request=${handle}&permission=${permission}&permission=${permission}`,
			`request=${handle}&permission=${permission}&permission=p_other`,
			`request=${handle}&permission=`, `request=${handle}&permission`, `request=${handle}&permission=p+1`,
			`request=${handle}&permission=${'p'.repeat(129)}`, `request=${handle}&permission=a.b`, 'permission=p_1', '',
		];
		for (const members of bad) {
			assert.equal((await w.agent.handleReturn([session], `${iss}&${members}`)).outcome, 'ignored', members);
			assert.equal(await attempt(), 'open');
		}
		assert.equal(reads(), 0);
		const turned = `permission=${permission}&request=${handle}&${iss}`;
		assert.equal((await w.agent.handleReturn([session], turned)).outcome, 'connected');
	});

	test('a member the agent does not read changes nothing', async () => {
		const { session, query } = await started();
		const outcome = await w.agent.handleReturn([session], `${query}&status=revoked&text=hello&decision=yes`);
		assert.equal(outcome.outcome, 'connected');
		assert.equal((await w.agent.personalization()).paragraph, FIRST_TEXT);
	});

	test('not-shared: a return with no permission ends the attempt and makes no read', async () => {
		const { handle, session, permission } = await started();
		assert.deepEqual(await w.agent.handleReturn([session], w.stub.decline(handle)), { outcome: 'not-shared' });
		assert.equal(await attempt(), 'none');
		assert.equal(await state(), 'none');
		assert.equal((await w.agent.handleReturn([session], w.stub.back(handle, permission))).outcome, 'ignored');
		assert.equal(reads(), 0);
	});

	test('refused: the first read answered 404 ends the attempt and drops the id', async () => {
		const { handle, session } = await started();
		const outcome = await w.agent.handleReturn([session], w.stub.back(handle, 'p_unknown'));
		assert.deepEqual(outcome, { outcome: 'refused' });
		assert.equal(await attempt(), 'none');
		assert.equal(await state(), 'none');
		assert.equal((await w.agent.sync()).outcome, 'not-connected');
		assert.equal(reads(), 1);
		assert.equal(w.stateFile(), null);
	});

	test('waiting: a first read with no usable response keeps the attempt open and the state none', async () => {
		const faults = [{ kind: 'status', status: 500 }, { kind: 'raw', body: '{"status":"active"}' }, { kind: 'hang' }] as const;
		for (const fault of faults) {
			const retry = await w.approve('keepCurrent');
			w.stub.fault('read', fault);
			assert.equal((await w.agent.handleReturn([retry.session], retry.query)).outcome, 'waiting', JSON.stringify(fault));
			assert.equal(await attempt(), 'open');
			assert.equal(await state(), 'none');
		}
	});

	test('the pause: a sync after a failed first try waits out what is left of one second', async () => {
		const { session, query } = await started();
		w.stub.fault('read', { kind: 'status', status: 503 });
		assert.equal((await w.agent.handleReturn([session], query)).outcome, 'waiting');
		w.clock.advance(400);
		assert.equal((await w.agent.sync()).outcome, 'updated');
		assert.deepEqual(w.pauses, [600]);
		assert.match(w.stub.seen.at(-1)?.path ?? '', /\?request=r_/);
		assert.equal(await attempt(), 'none');
		assert.equal(await state(), 'active');
	});

	test('the pause is not repeated when a second has passed, and is counted from the end of the last try', async () => {
		const { session, query } = await started();
		w.stub.fault('read', { kind: 'status', status: 503 });
		await w.agent.handleReturn([session], query);
		w.clock.advance(1000);
		w.stub.fault('read', { kind: 'status', status: 503 });
		assert.equal((await w.agent.sync()).outcome, 'unreachable');
		assert.deepEqual(w.pauses, []);
		assert.equal((await w.agent.sync()).outcome, 'updated');
		assert.deepEqual(w.pauses, [1000]);
	});

	test('a 401 on the first read gets one new token and one more read in the same call, with no pause', async () => {
		const { session, query } = await started();
		await w.client.createRequest();
		w.stub.expireTokens();
		const tokens = w.stub.count('token');
		assert.equal((await w.agent.handleReturn([session], query)).outcome, 'connected');
		assert.equal(w.stub.count('token'), tokens + 1);
		assert.equal(w.stub.count('read'), 2);
		assert.deepEqual(w.pauses, []);
	});

	test('a first read answered revoked or expired is a connected return, and the permission is over', async () => {
		const { permission, session, query } = await started();
		w.stub.revoke(permission);
		assert.equal((await w.agent.handleReturn([session], query)).outcome, 'connected');
		assert.equal(await state(), 'revoked');
		assert.equal((await w.agent.sync()).outcome, 'revoked');
	});

	test('decideBy ends an attempt that is waiting for the browser, with no call needed', async () => {
		const { session, query } = await started();
		w.clock.set('2026-12-01T12:14:59Z');
		assert.equal(await attempt(), 'open');
		w.clock.set('2026-12-01T12:15:00Z');
		assert.equal(await attempt(), 'none');
		assert.equal((await w.agent.handleReturn([session], query)).outcome, 'ignored');
		assert.equal(reads(), 0);
	});

	test('decideBy ends an attempt that is waiting for its first read, and a sync then sends nothing', async () => {
		const { session, query } = await started();
		w.stub.fault('read', { kind: 'status', status: 500 });
		assert.equal((await w.agent.handleReturn([session], query)).outcome, 'waiting');
		w.clock.set('2026-12-01T12:15:00Z');
		assert.equal(await attempt(), 'none');
		assert.equal((await w.agent.sync()).outcome, 'not-connected');
		assert.equal(reads(), 1);
		assert.equal(await state(), 'none');
	});

	test('decideBy during the pause ends the attempt before the read is sent, and the sync reports unreachable', async () => {
		const { session, query } = await started();
		w.clock.set('2026-12-01T12:14:59.500Z');
		w.stub.fault('read', { kind: 'status', status: 500 });
		await w.agent.handleReturn([session], query);
		assert.equal((await w.agent.sync()).outcome, 'unreachable');
		assert.equal(reads(), 1);
		assert.equal(await attempt(), 'none');
		assert.equal((await w.agent.sync()).outcome, 'not-connected');
	});

	test('a reply that arrives after decideBy is dropped: the return is ignored and nothing is kept', async () => {
		const { session, query } = await started();
		w.stub.fault('read', { kind: 'effect', run: () => w.clock.set('2026-12-01T12:15:00Z') });
		assert.equal((await w.agent.handleReturn([session], query)).outcome, 'ignored');
		assert.equal(await state(), 'none');
		assert.equal(await attempt(), 'none');
		assert.equal(w.stateFile(), null);
	});

	test('a sync whose first read ends after decideBy reports unreachable and the attempt is over', async () => {
		const { session, query } = await started();
		w.stub.fault('read', { kind: 'status', status: 500 });
		await w.agent.handleReturn([session], query);
		w.clock.advance(1000);
		w.stub.fault('read', { kind: 'effect', run: () => w.clock.set('2026-12-01T12:15:00Z') });
		assert.equal((await w.agent.sync()).outcome, 'unreachable');
		assert.equal(await attempt(), 'none');
		assert.equal(await state(), 'none');
		assert.equal((await w.agent.sync()).outcome, 'not-connected');
	});

	test('a restart ends an open attempt', async () => {
		const { session, query } = await started();
		await w.restart();
		assert.equal(await attempt(), 'none');
		assert.equal((await w.agent.handleReturn([session], query)).outcome, 'ignored');
		assert.equal((await w.agent.sync()).outcome, 'not-connected');
	});
});
