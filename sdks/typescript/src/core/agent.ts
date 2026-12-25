import { createHash } from 'node:crypto';
import type { PersonalAgentClient } from './client.ts';
import type { Clock, Timer } from './clock.ts';
import { applyFirstRead, applyRead, isOver, liveAttempt, overOutcome, report, settle } from './model.ts';
import type {
	Attempt,
	ConnectOutcome,
	FirstReadResult,
	Permission,
	Personalization,
	ReturnOutcome,
	SyncOutcome,
} from './model.ts';
import { parseReturnQuery } from './parse.ts';
import type { Instant } from './time.ts';

/** What the agent knows about its own reads. Kept in memory only. */
export type ReadLog = {
	readonly lastEndedAt: Instant | null;
	readonly lastAnsweredAt: Instant | null;
	readonly lastUsable: boolean;
	/** The last read of the permission the app holds was answered 404: the personal agent does not know it. */
	readonly notFound: boolean;
};

/**
 * The app holds a permission that stands but no text, and the personal agent answered 404 to the last read of it. It
 * was started again with empty data, or another agent now lives at that address. Section 4 of the contract lets a
 * company stop reading a permission that keeps answering that, and the customer can only start again.
 */
export function isGone(permission: Permission | null, reads: ReadLog): boolean {
	return permission !== null && !isOver(permission) && permission.held.kind !== 'active' && reads.notFound;
}

/** Everything a page or a scheduler needs, as of one moment. */
export type View = {
	readonly now: Instant;
	readonly attempt: Attempt;
	readonly permission: Permission | null;
	readonly reads: ReadLog;
};

export type Agent = {
	ready(): Promise<void>;
	personalization(): Promise<Personalization>;
	view(): Promise<View>;
	/** The test interface's act. A permission held that is not over is kept, whatever the last read was. */
	connect(): Promise<ConnectOutcome>;
	/**
	 * The app's act, for the button of a customer who sees the page. On a permission the personal agent seems to no
	 * longer know (`isGone`) it reads once more first, and drops the permission only if that read is answered 404 too.
	 * Otherwise nothing is dropped, nothing is started, and the page shows what the read gave.
	 */
	connectAnew(): Promise<ConnectOutcome | { readonly outcome: 'kept' }>;
	handleReturn(sessions: readonly string[], query: string): Promise<ReturnOutcome>;
	sync(): Promise<SyncOutcome>;
	subscribe(listener: () => void): () => void;
	close(): Promise<void>;
};

export type AgentOptions = {
	readonly initial: Permission | null;
	readonly client: PersonalAgentClient;
	/** Keeps what the agent holds. `null` is nothing held: the file goes. */
	readonly save: (permission: Permission | null, reading: boolean) => Promise<void>;
	readonly beginRead: () => Promise<void>;
	readonly clock: Clock;
	readonly newSession: () => string;
	readonly warn: (message: string) => void;
};

export const RETRY_PAUSE_MS = 1000;
const NO_ATTEMPT: Attempt = { kind: 'none' };
const NO_READS: ReadLog = { lastEndedAt: null, lastAnsweredAt: null, lastUsable: true, notFound: false };

function digest(value: string): string {
	return createHash('sha256').update(value).digest('hex');
}

function sameSession(held: string, offered: string): boolean {
	return digest(held) === digest(offered);
}

export function createAgent(options: AgentOptions): Agent {
	const { client, save, beginRead, clock, warn } = options;
	let permission = options.initial;
	let attempt: Attempt = NO_ATTEMPT;
	let reads: ReadLog = NO_READS;
	let reading = false;
	let writes: Promise<void> = Promise.resolve();
	let writeFailure: { readonly error: unknown } | undefined;
	let queue: Promise<unknown> = Promise.resolve();
	let timers: Timer[] = [];
	let closed = false;
	const listeners = new Set<() => void>();

	function reportError(error: unknown): void {
		warn(error instanceof Error ? error.message : String(error));
	}

	function changed(): void {
		for (const listener of [...listeners]) listener();
	}

	function serial<T>(task: () => Promise<T>): Promise<T> {
		const run = queue.then(task);
		queue = run.catch(() => undefined);
		return run;
	}

	/** The clock decides when a text is deleted and when an attempt ends. Nothing waits for a call. */
	function arm(): void {
		for (const timer of timers) timer.cancel();
		timers = [];
		if (closed || writeFailure !== undefined) return;
		const wake = (): void => void refresh().catch(reportError);
		if (permission?.held.kind === 'active') timers.push(clock.at(permission.held.useBy, wake));
		if (attempt.kind !== 'none') timers.push(clock.at(attempt.decideBy, wake));
	}

	function setAttempt(next: Attempt): void {
		attempt = next;
		arm();
		changed();
	}

	function requireStore(): void {
		if (writeFailure !== undefined) throw writeFailure.error;
	}

	function enqueueWrite(write: () => Promise<void>): Promise<void> {
		const run = writes.then(async () => {
			requireStore();
			await write();
		});
		writes = run.catch((error: unknown) => {
			writeFailure = { error };
			permission = null;
			arm();
		});
		return run;
	}

	/** Keeps `next` as the permission, in memory, for the timers and the listeners, and in the file. `null` is nothing held. */
	async function commit(next: Permission | null): Promise<void> {
		requireStore();
		permission = next;
		const duringRead = reading;
		const run = enqueueWrite(() => save(next, duringRead));
		arm();
		changed();
		await run;
	}

	/**
	 * Where a read is put in the read log. `notFound` is what the read says of the permission held: true for a 404,
	 * false for any other answer, and null for the first read of an attempt, which is not a read of the permission held.
	 * Only this function and `dropGone`, which clears the flag with the permission, write the log.
	 */
	function noteRead(endedAt: Instant, usable: boolean, notFound: boolean | null): void {
		reads = {
			lastEndedAt: endedAt,
			lastAnsweredAt: usable ? endedAt : reads.lastAnsweredAt,
			lastUsable: usable,
			notFound: notFound ?? reads.notFound,
		};
	}

	async function refresh(): Promise<Permission | null> {
		for (;;) {
			requireStore();
			const now = clock.now();
			const live = liveAttempt(attempt, now);
			if (live !== attempt) setAttempt(live);
			const settled = permission === null ? null : settle(permission, now);
			if (settled !== null && settled !== permission) await commit(settled);
			const pending = writes;
			await pending;
			requireStore();
			if (pending === writes) return permission;
		}
	}

	async function waitUntil(target: Instant): Promise<void> {
		for (let left = target - clock.now(); left > 0; left = target - clock.now()) await clock.sleep(left);
	}

	async function firstRead(): Promise<FirstReadResult | { readonly kind: 'no-first-read' }> {
		let waiting = liveAttempt(attempt, clock.now());
		if (waiting.kind !== 'awaiting-first-read') return { kind: 'no-first-read' };
		if (waiting.lastTryEndedAt !== null) {
			await waitUntil(waiting.lastTryEndedAt + RETRY_PAUSE_MS);
			waiting = liveAttempt(attempt, clock.now());
			if (waiting.kind !== 'awaiting-first-read') return { kind: 'over' };
		}
		const reply = await client.readPermission(waiting.permissionId, {
			kind: 'request',
			handle: waiting.handle,
			decideBy: waiting.decideBy,
		});
		const endedAt = clock.now();
		if (attempt.kind !== 'awaiting-first-read' || attempt.handle !== waiting.handle) return { kind: 'over' };
		const step = applyFirstRead(waiting, reply, endedAt);
		if (step.result.kind !== 'over') noteRead(endedAt, step.result.kind !== 'waiting', null);
		setAttempt(step.attempt);
		if (step.result.kind === 'connected') await commit(step.result.applied.permission);
		return step.result;
	}

	async function connect(): Promise<ConnectOutcome> {
		await refresh();
		if (permission !== null && !isOver(permission)) return { outcome: 'connected' };
		setAttempt(NO_ATTEMPT);
		const reply = await client.createRequest();
		if (reply.kind === 'unusable') {
			warn(`request gave no usable response: ${reply.reason}`);
			return { outcome: 'unreachable', reason: reply.reason };
		}
		const session = options.newSession();
		const goTo = client.connectUrl(reply.handle);
		setAttempt({ kind: 'awaiting-browser', handle: reply.handle, decideBy: reply.decideBy, session, goTo });
		return { outcome: 'started', goTo, session };
	}

	/**
	 * A permission that seems gone is read once more, and forgotten (in the file too) only when that read is answered
	 * 404 too: one 404 can be another program on the port for a moment, and the contract's words are a permission
	 * "that keeps answering 404".
	 */
	function dropGone(): Promise<'not-gone' | 'kept' | 'dropped'> {
		return serial(async () => {
			await refresh();
			if (!isGone(permission, reads)) return 'not-gone';
			await syncHeld();
			if (!isGone(permission, reads)) return 'kept';
			reads = { ...reads, notFound: false };
			await commit(null);
			return 'dropped';
		});
	}

	async function connectAnew(): Promise<ConnectOutcome | { readonly outcome: 'kept' }> {
		return (await dropGone()) === 'kept' ? { outcome: 'kept' } : connect();
	}

	async function handleReturn(sessions: readonly string[], query: string): Promise<ReturnOutcome> {
		requireStore();
		const parsed = parseReturnQuery(query);
		const current = liveAttempt(attempt, clock.now());
		if (
			!parsed.ok ||
			current.kind !== 'awaiting-browser' ||
			parsed.value.iss !== client.issuer ||
			parsed.value.request !== current.handle ||
			!sessions.some((offered) => sameSession(current.session, offered))
		) {
			return { outcome: 'ignored' };
		}
		const { permission: permissionId } = parsed.value;
		if (permissionId === null) {
			setAttempt(NO_ATTEMPT);
			return { outcome: 'not-shared' };
		}
		setAttempt({
			kind: 'awaiting-first-read',
			handle: current.handle,
			decideBy: current.decideBy,
			permissionId,
			lastTryEndedAt: null,
		});
		const result = await serial(firstRead);
		switch (result.kind) {
			case 'connected':
				return { outcome: 'connected' };
			case 'refused':
				return { outcome: 'refused' };
			case 'waiting':
				warn(`first read gave no usable response: ${result.reason}`);
				return { outcome: 'waiting' };
			case 'over':
			case 'no-first-read':
				return { outcome: 'ignored' };
		}
	}

	async function syncHeld(): Promise<SyncOutcome> {
		if (permission === null) return { outcome: 'not-connected' };
		const closedOutcome = overOutcome(permission);
		if (closedOutcome !== undefined) return closedOutcome;
		const { id, received } = permission;
		reading = true;
		await enqueueWrite(beginRead);
		requireStore();
		const reply = await client.readPermission(id, { kind: 'received', version: received });
		const endedAt = clock.now();
		requireStore();
		const current = permission;
		if (current === null) return { outcome: 'not-connected' };
		const applied = applyRead(current, reply, endedAt);
		noteRead(endedAt, applied.outcome.outcome !== 'unreachable', reply.kind === 'not-found');
		reading = false;
		await commit(applied.permission);
		if (applied.outcome.outcome === 'unreachable') warn(`read gave no usable response: ${applied.outcome.reason}`);
		return applied.outcome;
	}

	async function syncNow(): Promise<SyncOutcome> {
		await refresh();
		const first = await firstRead();
		switch (first.kind) {
			case 'no-first-read':
				return syncHeld();
			case 'connected':
				return first.applied.outcome;
			case 'refused':
				return { outcome: 'refused' };
			case 'waiting':
				warn(`first read gave no usable response: ${first.reason}`);
				return { outcome: 'unreachable', reason: first.reason };
			case 'over':
				return { outcome: 'unreachable', reason: 'decideBy came while the first read was under way' };
		}
	}

	async function personalization(): Promise<Personalization> {
		const held = await refresh();
		return report(held, attempt, clock.now());
	}

	async function view(): Promise<View> {
		const held = await refresh();
		const now = clock.now();
		return { now, attempt: liveAttempt(attempt, now), permission: held === null ? null : settle(held, now), reads };
	}

	async function close(): Promise<void> {
		closed = true;
		arm();
		await writes;
	}

	arm();
	const starting = refresh().then(() => undefined);
	starting.catch(reportError);
	return {
		ready: () => starting,
		personalization,
		view,
		connect,
		connectAnew,
		handleReturn,
		sync: () => serial(syncNow),
		subscribe(listener) {
			listeners.add(listener);
			return () => void listeners.delete(listener);
		},
		close,
	};
}
