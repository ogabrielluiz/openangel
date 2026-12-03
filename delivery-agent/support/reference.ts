import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import type { App, AppOptions } from './app.ts';

const REFERENCE = join(import.meta.dirname, '..', '..', 'app-reference');

export const reference = (name: string, extension = 'html'): string => readFileSync(join(REFERENCE, `${name}.${extension}`), 'utf8');

const REFERENCE_AGENT = 'http://127.0.0.1:8787';
const REFERENCE_HANDLE = 'r_Jm4tQ9wZc2Hx';

// The reference shows Thu 10 Dec, 12:06, and the stub answers with a use time of a minute after it is read.
const DEMO_START = new Date(2026, 11, 10, 12, 5, 0).toISOString();
export const DEMO: AppOptions = { start: DEMO_START, env: { OA_STOP_WITHIN_SECONDS: '60' } };

/** The page as the reference shows it: the stub's address is the reference agent, and its handle the reference handle. */
export function asReference(a: App, text: string, handle?: string): string {
	const moved = text.replaceAll(a.stub.origin, REFERENCE_AGENT);
	return handle === undefined ? moved : moved.replaceAll(handle, REFERENCE_HANDLE);
}
