import type { Clock, Timer } from '../../../sdks/typescript/src/core/clock.ts';

export type TestClock = Clock & {
	set(iso: string): void;
	advance(ms: number): void;
	readonly pauses: number[];
	/** How many sleeps in `wait` mode have not ended yet. */
	sleeping(): number;
};

export type TestClockOptions = {
	/** `advance`: a sleep records its length and moves the clock by it at once. `wait`: a sleep ends when the clock is moved. */
	readonly sleeps?: 'advance' | 'wait';
};

type Entry = { readonly instant: number; readonly run: () => void };

export function testClock(startIso: string, options: TestClockOptions = {}): TestClock {
	let current = Date.parse(startIso);
	let sleepers = 0;
	const entries = new Set<Entry>();
	const pauses: number[] = [];

	function runDue(): void {
		for (;;) {
			const due = [...entries].filter((entry) => entry.instant <= current).sort((a, b) => a.instant - b.instant)[0];
			if (due === undefined) return;
			entries.delete(due);
			due.run();
		}
	}

	function at(instant: number, run: () => void): Timer {
		const entry: Entry = { instant, run };
		entries.add(entry);
		return { cancel: () => void entries.delete(entry) };
	}

	function now(): number {
		return current;
	}

	function sleep(ms: number): Promise<void> {
		if ((options.sleeps ?? 'advance') === 'wait') {
			sleepers += 1;
			return new Promise((resolve) => void at(current + ms, () => ((sleepers -= 1), resolve())));
		}
		pauses.push(ms);
		current += ms;
		runDue();
		return Promise.resolve();
	}

	return {
		now,
		at,
		sleep,
		pauses,
		set(iso) {
			current = Date.parse(iso);
			runDue();
		},
		advance(ms) {
			current += ms;
			runDue();
		},
		sleeping: () => sleepers,
	};
}
