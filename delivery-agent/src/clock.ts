import { readFileSync } from 'node:fs';
import type { Instant } from './time.ts';

export type Timer = { cancel(): void };

/** The one source of time. `at` runs `run` once the clock reads `instant` or later. */
export type Clock = {
	now(): Instant;
	sleep(ms: number): Promise<void>;
	at(instant: Instant, run: () => void): Timer;
};

const MAX_TIMER_MS = 2 ** 31 - 1;
const POLL_MS = 500;
const RELOAD_MS = 250;
const MAX_OFFSET_SECONDS = 10_000_000_000;

/** The offset the text of an offset file asks for, in milliseconds. Anything but a whole number adds nothing. */
export function offsetMillis(text: string): number {
	const trimmed = text.trim();
	if (!/^[+-]?\d{1,11}$/.test(trimmed)) return 0;
	const seconds = Number(trimmed);
	return Math.abs(seconds) > MAX_OFFSET_SECONDS ? 0 : seconds * 1000;
}

function readOffset(path: string): number {
	try {
		return offsetMillis(readFileSync(path, 'utf8'));
	} catch {
		return 0;
	}
}

type Entry = { readonly instant: Instant; readonly run: () => void };

/** Real time, plus the seconds an optional file holds. A change of the file is seen within `POLL_MS`. */
export function createClock(offsetFile?: string): Clock {
	const entries = new Set<Entry>();
	let offset = 0;
	let loadedAt = Number.NEGATIVE_INFINITY;
	let wake: NodeJS.Timeout | undefined;

	function now(): Instant {
		const real = Date.now();
		if (offsetFile !== undefined && real - loadedAt >= RELOAD_MS) {
			loadedAt = real;
			offset = readOffset(offsetFile);
		}
		return real + offset;
	}

	function arm(): void {
		clearTimeout(wake);
		wake = undefined;
		if (entries.size === 0) return;
		const current = now();
		let next = Number.POSITIVE_INFINITY;
		for (const entry of entries) next = Math.min(next, entry.instant);
		const wait = offsetFile === undefined ? MAX_TIMER_MS : POLL_MS;
		wake = setTimeout(fire, Math.min(Math.max(next - current, 0), wait));
		wake.unref();
	}

	function fire(): void {
		wake = undefined;
		const current = now();
		const due = [...entries].filter((entry) => entry.instant <= current).sort((a, b) => a.instant - b.instant);
		for (const entry of due) {
			entries.delete(entry);
			entry.run();
		}
		arm();
	}

	function at(instant: Instant, run: () => void): Timer {
		const entry: Entry = { instant, run };
		entries.add(entry);
		arm();
		return {
			cancel() {
				entries.delete(entry);
			},
		};
	}

	return { now, at, sleep: (ms) => new Promise((resolve) => void at(now() + ms, resolve)) };
}
