import assert from 'node:assert/strict';
import { describe, test } from 'node:test';
import { applyFirstRead, applyRead, attemptEnded, attemptOpen, freshPermission, isOver, liveAttempt, report, settle } from '../../../sdks/typescript/src/core/model.ts';
import type { AwaitingFirstRead, Attempt, Held, Permission, ReadReply } from '../../../sdks/typescript/src/core/model.ts';

const NOW = Date.parse('2026-12-01T12:00:00Z');
const TOMORROW = Date.parse('2026-12-02T12:00:00Z');

function active(text: string, version: number, useBy = TOMORROW, received = version): Permission {
	return { id: 'p_1', held: { kind: 'active', text, version, useBy }, received };
}

function answer(text: string, version: number, useBy = TOMORROW): ReadReply {
	return { kind: 'answer', answer: { text, version, useBy } };
}

function holding(held: Held, received = 0): Permission {
	return { id: 'p_1', held, received };
}

test('row 1: a read that returns an answer keeps text, version, and useBy in place of what was held', () => {
	const first = applyRead(freshPermission('p_1'), answer('one', 1), NOW);
	assert.deepEqual(first.outcome, { outcome: 'updated' });
	assert.deepEqual(first.permission, active('one', 1));
	const second = applyRead(first.permission, answer('two', 2, TOMORROW + 1000), NOW);
	assert.deepEqual(second.outcome, { outcome: 'updated' });
	assert.deepEqual(second.permission, active('two', 2, TOMORROW + 1000));
});

test('row 1: the same version with the same text is unchanged and takes the new useBy', () => {
	const result = applyRead(active('one', 1), answer('one', 1, TOMORROW + 5000), NOW);
	assert.deepEqual(result.outcome, { outcome: 'unchanged' });
	assert.deepEqual(result.permission, active('one', 1, TOMORROW + 5000));
});

test('row 2: active with no answer clears the answer before its useBy', () => {
	const result = applyRead(active('secret', 2), { kind: 'nothing' }, NOW);
	assert.deepEqual(result.outcome, { outcome: 'cleared' });
	assert.deepEqual(result.permission.held, { kind: 'cleared' });
	assert.equal(isOver(result.permission), false);
	assert.equal(JSON.stringify(result.permission).includes('secret'), false);
});

test('row 3: revoked deletes the answer and ends the permission', () => {
	const result = applyRead(active('secret', 1), { kind: 'revoked' }, NOW);
	assert.deepEqual(result.outcome, { outcome: 'revoked' });
	assert.deepEqual(result.permission.held, { kind: 'revoked' });
	assert.equal(isOver(result.permission), true);
	assert.equal(JSON.stringify(result.permission).includes('secret'), false);
});

test('row 4: an expired permission deletes the answer and ends the permission', () => {
	const result = applyRead(active('secret', 1), { kind: 'expired' }, NOW);
	assert.deepEqual(result.outcome, { outcome: 'permission-expired' });
	assert.deepEqual(result.permission.held, { kind: 'expired', over: true });
	assert.equal(isOver(result.permission), true);
});

test('row 5: the clock reaching useBy expires the answer, and the permission stays open', () => {
	const held = active('secret', 1, NOW + 5000);
	assert.equal(settle(held, NOW + 4999).held.kind, 'active');
	const after = settle(held, NOW + 5000);
	assert.deepEqual(after.held, { kind: 'expired', over: false });
	assert.equal(isOver(after), false);
	assert.equal(after.received, 1);
	assert.equal(settle(held, NOW + 86_400_000).held.kind, 'expired');
	const reread = applyRead(after, answer('secret', 1, TOMORROW), NOW + 6000);
	assert.deepEqual(reread.outcome, { outcome: 'updated' });
	assert.equal(reread.permission.held.kind, 'active');
});

test('row 6: no usable response leaves the answer in place until its useBy', () => {
	const held = active('keep', 1);
	for (const reply of [{ kind: 'unusable', reason: 'timeout' }, { kind: 'not-found' }] satisfies ReadReply[]) {
		const result = applyRead(held, reply, NOW);
		assert.equal(result.outcome.outcome, 'unreachable');
		assert.equal(result.permission, held);
	}
	const late = applyRead(active('gone', 1, NOW - 1000), { kind: 'unusable', reason: 'timeout' }, NOW);
	assert.deepEqual(late.permission.held, { kind: 'expired', over: false });
});

test('a 200 that lowers the version, or keeps it with other text, is ignored with its useBy', () => {
	const held = active('two', 2);
	const lower = applyRead(held, answer('one', 1, TOMORROW + 9999), NOW);
	assert.equal(lower.outcome.outcome, 'unreachable');
	assert.equal(lower.permission, held);
	const other = applyRead(held, answer('other', 2, TOMORROW + 9999), NOW);
	assert.equal(other.outcome.outcome, 'unreachable');
	assert.equal(other.permission, held);
});

test('once the answer is deleted any version may come next, and received keeps the highest', () => {
	const cleared = applyRead(active('three', 3), { kind: 'nothing' }, NOW).permission;
	assert.equal(cleared.received, 3);
	const again = applyRead(cleared, answer('again', 1), NOW);
	assert.deepEqual(again.outcome, { outcome: 'updated' });
	assert.equal(again.permission.received, 3);
	const expired = settle(active('three', 3, NOW), NOW);
	assert.deepEqual(applyRead(expired, answer('three', 3), NOW - 1).outcome, { outcome: 'updated' });
});

test('received is 0 before any version was kept and follows the highest kept', () => {
	const fresh = freshPermission('p_1');
	assert.equal(fresh.received, 0);
	assert.equal(applyRead(fresh, { kind: 'nothing' }, NOW).permission.received, 0);
	const one = applyRead(fresh, answer('a', 1), NOW).permission;
	const two = applyRead(one, answer('b', 2), NOW).permission;
	const nine = applyRead(two, answer('c', 9), NOW).permission;
	assert.deepEqual([one.received, two.received, nine.received], [1, 2, 9]);
	assert.equal(applyRead(nine, { kind: 'revoked' }, NOW).permission.received, 9);
	assert.equal(applyRead(nine, { kind: 'expired' }, NOW).permission.received, 9);
});

test('an answer that arrives past its useBy is held as expired and its version counts as kept', () => {
	const result = applyRead(freshPermission('p_1'), answer('late', 4, NOW - 1000), NOW);
	assert.deepEqual(result.outcome, { outcome: 'updated' });
	assert.deepEqual(result.permission, holding({ kind: 'expired', over: false }, 4));
	assert.equal(JSON.stringify(result.permission).includes('late'), false);
	const again = applyRead(result.permission, answer('late', 4, NOW - 1000), NOW);
	assert.deepEqual(again.outcome, { outcome: 'updated' });
});

test('a permission that is over answers revoked or permission-expired and nothing a read says changes it', () => {
	const reads: ReadReply[] = [answer('x', 9), { kind: 'nothing' }, { kind: 'expired' }, { kind: 'revoked' }];
	for (const read of reads) {
		const revoked = applyRead(holding({ kind: 'revoked' }, 2), read, NOW);
		assert.deepEqual(revoked.outcome, { outcome: 'revoked' });
		assert.equal(revoked.permission.held.kind, 'revoked');
		const ended = applyRead(holding({ kind: 'expired', over: true }, 2), read, NOW);
		assert.deepEqual(ended.outcome, { outcome: 'permission-expired' });
		assert.deepEqual(ended.permission.held, { kind: 'expired', over: true });
	}
});

test('report gives every state, and reaches expired by the clock while idle', () => {
	const none: Attempt = { kind: 'none' };
	assert.deepEqual(report(null, none, NOW), { attempt: 'none', state: 'none', paragraph: null, version: null, useBy: null });
	const held = active('I like soup.', 3, NOW + 5000);
	assert.deepEqual(report(held, none, NOW), {
		attempt: 'none',
		state: 'active',
		paragraph: 'I like soup.',
		version: 3,
		useBy: '2026-12-01T12:00:05Z',
	});
	assert.equal(report(held, none, NOW + 4999).state, 'active');
	assert.deepEqual(report(held, none, NOW + 5000), { attempt: 'none', state: 'expired', paragraph: null, version: null, useBy: null });
	const rest: Held[] = [{ kind: 'cleared' }, { kind: 'revoked' }, { kind: 'expired', over: true }];
	for (const held of rest) {
		assert.deepEqual(report(holding(held), none, NOW), {
			attempt: 'none',
			state: held.kind,
			paragraph: null,
			version: null,
			useBy: null,
		});
	}
});

test('an attempt is open until decideBy and over from that moment, with no call needed', () => {
	const waiting: Attempt = { kind: 'awaiting-browser', handle: 'r_1', decideBy: NOW + 60_000, session: 's', goTo: 'http://127.0.0.1:1/openangel/connect/r_1' };
	const reading: Attempt = { kind: 'awaiting-first-read', handle: 'r_1', decideBy: NOW + 60_000, permissionId: 'p_1', lastTryEndedAt: null };
	for (const attempt of [waiting, reading]) {
		assert.equal(attemptOpen(attempt, NOW), true);
		assert.equal(attemptOpen(attempt, NOW + 59_999), true);
		assert.equal(attemptOpen(attempt, NOW + 60_000), false);
		assert.deepEqual(liveAttempt(attempt, NOW + 60_000), { kind: 'none' });
		assert.equal(report(null, attempt, NOW).attempt, 'open');
		assert.equal(report(null, attempt, NOW + 60_000).attempt, 'none');
	}
	assert.equal(attemptOpen({ kind: 'none' }, NOW), false);
});

test('the useBy of a held answer is shown as the contract writes a time', () => {
	const held = active('x', 1, Date.parse('2026-12-02T12:00:05.250Z'));
	assert.equal(report(held, { kind: 'none' }, NOW).useBy, '2026-12-02T12:00:05.250Z');
});

describe('the rules of an attempt for its first read', () => {
	const reading: AwaitingFirstRead = { kind: 'awaiting-first-read', handle: 'r_1', decideBy: NOW + 60_000, permissionId: 'p_9', lastTryEndedAt: null };

	test('an answer connects: the attempt ends and the read is applied to a new permission', () => {
		const step = applyFirstRead(reading, answer('one', 1), NOW);
		assert.deepEqual(step.attempt, { kind: 'none' });
		assert.equal(step.result.kind, 'connected');
		assert.deepEqual(step.result.kind === 'connected' && step.result.applied.permission, { ...active('one', 1), id: 'p_9' });
	});

	test('revoked, expired and nothing are connected returns too', () => {
		for (const reply of [{ kind: 'revoked' }, { kind: 'expired' }, { kind: 'nothing' }] satisfies ReadReply[]) {
			assert.equal(applyFirstRead(reading, reply, NOW).result.kind, 'connected');
		}
	});

	test('a 404 ends the attempt and drops the id', () => {
		assert.deepEqual(applyFirstRead(reading, { kind: 'not-found' }, NOW), { attempt: { kind: 'none' }, result: { kind: 'refused' } });
	});

	test('no usable response keeps the attempt and notes when the try ended', () => {
		const step = applyFirstRead(reading, { kind: 'unusable', reason: 'timeout' }, NOW + 5);
		assert.deepEqual(step.attempt, { ...reading, lastTryEndedAt: NOW + 5 });
		assert.deepEqual(step.result, { kind: 'waiting', reason: 'timeout' });
	});

	test('from decideBy any reply is dropped and nothing is kept', () => {
		for (const reply of [answer('one', 1), { kind: 'not-found' }, { kind: 'unusable', reason: 'x' }] satisfies ReadReply[]) {
			assert.notEqual(applyFirstRead(reading, reply, NOW + 59_999).result.kind, 'over');
			assert.deepEqual(applyFirstRead(reading, reply, NOW + 60_000), { attempt: { kind: 'none' }, result: { kind: 'over' } });
		}
	});
});

test('an attempt has ended from its decideBy on, and not a millisecond before', () => {
	const decideBy = NOW + 60_000;
	assert.equal(attemptEnded({ decideBy }, decideBy - 1), false);
	assert.equal(attemptEnded({ decideBy }, decideBy), true);
	assert.equal(attemptEnded({ decideBy }, decideBy + 1), true);
	// @ts-expect-error the attempt comes first: a time given in its place is not one
	const swapped = (): boolean => attemptEnded(decideBy, { decideBy });
	assert.equal(typeof swapped, 'function');
});
