import type { Agent, View } from './agent.ts';
import { RETRY_PAUSE_MS } from './agent.ts';
import type { Clock, Timer } from './clock.ts';
import { attemptEnded, isOver } from './model.ts';
import type { Instant } from './time.ts';

export type Rules = {
	/** How long to wait before a read when there is no answer to hold, or the last read gave no usable response. */
	readonly pauseMs: number;
	/** What the company asks for, to tell when the last answered read was if the agent has not read since it started. */
	readonly stopWithinMs: number;
	/** When the scheduler started: the time a wait is counted from when nothing has been read yet. */
	readonly since: Instant;
};

/**
 * A scheduled read is never planned for sooner than this after the end of the last read, whoever made that read: a
 * read that changes nothing must not start a loop. Only a scheduled read keeps the gap. A person's Check now reads at
 * once, also right after a scheduled read, and a first read that is sent again keeps the pause of its own, which the
 * agent holds.
 */
const MIN_GAP_MS = 1000;

/**
 * When the next scheduled read is due, or null when none is: the time `dueAt` gives, and no sooner than `MIN_GAP_MS`
 * after the end of the last read. Every choice about time in this file is made here, and the runner below only sets a
 * timer for the time this gives.
 */
export function nextRead(view: View, rules: Rules): Instant | null {
	const due = dueAt(view, rules);
	const { lastEndedAt } = view.reads;
	return due === null || lastEndedAt === null ? due : Math.max(due, lastEndedAt + MIN_GAP_MS);
}

/**
 * When a read is due, before the gap is kept. The contract leaves the timing to the company, and asks for one read
 * that returns the answer before each `useBy`.
 * - An answer is held: half the time from the last answered read to its `useBy`.
 * - No answer is held, or the last read gave no usable response: after the pause. If the answer would run out first,
 *   after half of what is left of it, so a failed read leaves room for another.
 * - A first read is waiting: one second after the last try, as the contract allows.
 * - Nothing when there is no permission, when it is over, or while the browser has not come back.
 */
function dueAt(view: View, rules: Rules): Instant | null {
	const { attempt, permission, reads } = view;
	if (attempt.kind === 'awaiting-browser') return null;
	if (attempt.kind === 'awaiting-first-read') {
		if (attempt.lastTryEndedAt === null) return null;
		const retry = attempt.lastTryEndedAt + RETRY_PAUSE_MS;
		return attemptEnded(attempt, retry) ? null : retry;
	}
	if (permission === null || isOver(permission)) return null;
	const { held } = permission;
	const lastEnded = reads.lastEndedAt ?? rules.since;
	if (held.kind !== 'active') return lastEnded + rules.pauseMs;
	if (!reads.lastUsable) return Math.min(lastEnded + rules.pauseMs, lastEnded + Math.floor((held.useBy - lastEnded) / 2));
	const answered = reads.lastAnsweredAt ?? Math.min(view.now, held.useBy - rules.stopWithinMs);
	return answered + Math.floor((held.useBy - answered) / 2);
}

export type Scheduler = {
	stop(): void;
	/**
	 * For tests, which move a test clock and then wait for what that started: nothing in the service calls it.
	 * Resolves once no plan and no scheduled read is under way. A read whose time has come is under way from that moment.
	 */
	idle(): Promise<void>;
};

export type SchedulerOptions = {
	readonly agent: Agent;
	readonly autoRefresh?: boolean;
	readonly clock: Clock;
	readonly pauseMs: number;
	readonly stopWithinMs: number;
	readonly warn: (message: string) => void;
};

/**
 * Decides when to call the read the agent already has. It builds no request of its own, so every rule of that read
 * holds for a scheduled read too: one at a time, none when the permission is over, the pause before a first read is
 * sent again.
 */
export function startScheduler(options: SchedulerOptions): Scheduler {
	const { agent, clock, warn } = options;
	const rules: Rules = { pauseMs: options.pauseMs, stopWithinMs: options.stopWithinMs, since: clock.now() };
	let timer: Timer | undefined;
	let planned: Instant | null = null;
	let generation = 0;
	let running = false;
	let stopped = false;
	const underWay = new Set<Promise<void>>();

	function track(work: Promise<void>): void {
		underWay.add(work);
		void work.finally(() => underWay.delete(work));
	}

	function replan(): void {
		track(plan().catch((error: unknown) => warn(String(error))));
	}

	async function plan(): Promise<void> {
		if (stopped || running) return;
		generation += 1;
		const mine = generation;
		const view = await agent.view();
		if (stopped || running || mine !== generation) return;
		const at = options.autoRefresh === false && view.attempt.kind === 'none' ? null : nextRead(view, rules);
		if (at === planned) return;
		timer?.cancel();
		planned = at;
		timer = at === null ? undefined : clock.at(at, () => track(run()));
	}

	async function run(): Promise<void> {
		timer = undefined;
		planned = null;
		running = true;
		try {
			await agent.sync();
		} catch (error) {
			warn(`scheduled read failed: ${error instanceof Error ? error.message : String(error)}`);
		} finally {
			running = false;
		}
		await plan().catch((error: unknown) => warn(String(error)));
	}

	const unsubscribe = agent.subscribe(replan);
	replan();
	return {
		stop() {
			stopped = true;
			unsubscribe();
			timer?.cancel();
		},
		async idle() {
			while (underWay.size > 0) await Promise.all([...underWay]);
		},
	};
}
