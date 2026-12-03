import { formatInstant } from './time.ts';
import type { Instant } from './time.ts';

export type Answer = {
	readonly text: string;
	readonly version: number;
	readonly useBy: Instant;
};

/** `expired` says whether the permission is over: false when only the answer ran out. `revoked` is always over. */
export type Held =
	| { readonly kind: 'none' }
	| ({ readonly kind: 'active' } & Answer)
	| { readonly kind: 'expired'; readonly over: boolean }
	| { readonly kind: 'cleared' }
	| { readonly kind: 'revoked' };

export type StateName = Held['kind'];

export type Permission = {
	readonly id: string;
	readonly held: Held;
	readonly received: number;
};

export type AwaitingBrowser = {
	readonly kind: 'awaiting-browser';
	readonly handle: string;
	readonly decideBy: Instant;
	readonly session: string;
	readonly goTo: string;
};

export type AwaitingFirstRead = {
	readonly kind: 'awaiting-first-read';
	readonly handle: string;
	readonly decideBy: Instant;
	readonly permissionId: string;
	readonly lastTryEndedAt: Instant | null;
};

export type Attempt = { readonly kind: 'none' } | AwaitingBrowser | AwaitingFirstRead;

export type ReadBody =
	| { readonly kind: 'answer'; readonly answer: Answer }
	| { readonly kind: 'nothing' }
	| { readonly kind: 'revoked' }
	| { readonly kind: 'expired' };

export type ReadReply =
	| ReadBody
	| { readonly kind: 'not-found' }
	| { readonly kind: 'unusable'; readonly reason: string };

export type ReadOutcome =
	| { readonly outcome: 'updated' }
	| { readonly outcome: 'unchanged' }
	| { readonly outcome: 'cleared' }
	| { readonly outcome: 'revoked' }
	| { readonly outcome: 'permission-expired' }
	| { readonly outcome: 'unreachable'; readonly reason: string };

export type SyncOutcome =
	| ReadOutcome
	| { readonly outcome: 'refused' }
	| { readonly outcome: 'not-connected' };

export type ConnectOutcome =
	| { readonly outcome: 'started'; readonly goTo: string; readonly session: string }
	| { readonly outcome: 'unreachable'; readonly reason: string }
	| { readonly outcome: 'connected' };

export type ReturnOutcome =
	| { readonly outcome: 'connected' }
	| { readonly outcome: 'not-shared' }
	| { readonly outcome: 'refused' }
	| { readonly outcome: 'waiting' }
	| { readonly outcome: 'ignored' };

export type Personalization = {
	readonly attempt: 'open' | 'none';
	readonly state: StateName;
	readonly paragraph: string | null;
	readonly version: number | null;
	readonly useBy: string | null;
};

export const NONE: Held = { kind: 'none' };

export function freshPermission(id: string): Permission {
	return { id, held: NONE, received: 0 };
}

export function isOver(permission: Permission): boolean {
	const { held } = permission;
	return held.kind === 'revoked' || (held.kind === 'expired' && held.over);
}

export function settle(permission: Permission, now: Instant): Permission {
	if (permission.held.kind === 'active' && now >= permission.held.useBy) {
		return { ...permission, held: { kind: 'expired', over: false } };
	}
	return permission;
}

/** What has a time of its own after which it is over: an attempt, or a read that is for one. */
export type Decides = { readonly decideBy: Instant };

/**
 * The one place that says when an attempt ends. From its `decideBy` the attempt is over: nothing is sent for it, and
 * nothing that arrives for it is kept. `at` is the moment asked about. The attempt comes first, as a whole, so that
 * the two numbers cannot be given the wrong way round.
 */
export function attemptEnded(attempt: Decides, at: Instant): boolean {
	return at >= attempt.decideBy;
}

export function liveAttempt(attempt: Attempt, now: Instant): Attempt {
	if (attempt.kind !== 'none' && attemptEnded(attempt, now)) return { kind: 'none' };
	return attempt;
}

export function attemptOpen(attempt: Attempt, now: Instant): boolean {
	return liveAttempt(attempt, now).kind !== 'none';
}

export function overOutcome(permission: Permission): ReadOutcome | undefined {
	if (!isOver(permission)) return undefined;
	return permission.held.kind === 'revoked' ? { outcome: 'revoked' } : { outcome: 'permission-expired' };
}

export type Applied = { readonly permission: Permission; readonly outcome: ReadOutcome };

export function applyRead(before: Permission, reply: ReadReply, now: Instant): Applied {
	const current = settle(before, now);
	const closed = overOutcome(current);
	if (closed !== undefined) return { permission: current, outcome: closed };
	switch (reply.kind) {
		case 'not-found':
			return unusable(current, 'status 404');
		case 'unusable':
			return unusable(current, reply.reason);
		case 'revoked':
			return { permission: { ...current, held: { kind: 'revoked' } }, outcome: { outcome: 'revoked' } };
		case 'expired':
			return {
				permission: { ...current, held: { kind: 'expired', over: true } },
				outcome: { outcome: 'permission-expired' },
			};
		case 'nothing':
			return { permission: { ...current, held: { kind: 'cleared' } }, outcome: { outcome: 'cleared' } };
		case 'answer':
			return applyAnswer(current, reply.answer, now);
	}
}

function applyAnswer(current: Permission, answer: Answer, now: Instant): Applied {
	const held = current.held;
	let outcome: ReadOutcome = { outcome: 'updated' };
	if (held.kind === 'active') {
		if (answer.version < held.version) return unusable(current, 'version lower than the version held');
		if (answer.version === held.version) {
			if (answer.text !== held.text) return unusable(current, 'same version with different text');
			outcome = { outcome: 'unchanged' };
		}
	}
	const next: Permission = {
		...current,
		held: { kind: 'active', ...answer },
		received: Math.max(current.received, answer.version),
	};
	return { permission: settle(next, now), outcome };
}

function unusable(current: Permission, reason: string): Applied {
	return { permission: current, outcome: { outcome: 'unreachable', reason } };
}

export type FirstReadResult =
	| { readonly kind: 'connected'; readonly applied: Applied }
	| { readonly kind: 'refused' }
	| { readonly kind: 'waiting'; readonly reason: string }
	| { readonly kind: 'over' };

export type FirstReadStep = { readonly attempt: Attempt; readonly result: FirstReadResult };

/**
 * The rules of an attempt for the reply to its first read, which ended at `endedAt`.
 * From `decideBy` the reply is dropped and nothing is kept. A 404 ends the attempt. No usable response keeps it,
 * and notes when the try ended. Any other reply ends it, with the read applied to a new permission.
 */
export function applyFirstRead(attempt: AwaitingFirstRead, reply: ReadReply, endedAt: Instant): FirstReadStep {
	const done: Attempt = { kind: 'none' };
	if (attemptEnded(attempt, endedAt)) return { attempt: done, result: { kind: 'over' } };
	if (reply.kind === 'not-found') return { attempt: done, result: { kind: 'refused' } };
	if (reply.kind === 'unusable') {
		return { attempt: { ...attempt, lastTryEndedAt: endedAt }, result: { kind: 'waiting', reason: reply.reason } };
	}
	return { attempt: done, result: { kind: 'connected', applied: applyRead(freshPermission(attempt.permissionId), reply, endedAt) } };
}

export function report(permission: Permission | null, attempt: Attempt, now: Instant): Personalization {
	const open = attemptOpen(attempt, now) ? 'open' : 'none';
	const held = permission === null ? NONE : settle(permission, now).held;
	if (held.kind === 'active') {
		return { attempt: open, state: 'active', paragraph: held.text, version: held.version, useBy: formatInstant(held.useBy) };
	}
	return { attempt: open, state: held.kind, paragraph: null, version: null, useBy: null };
}
