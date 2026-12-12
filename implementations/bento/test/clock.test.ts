import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, test } from 'node:test';
import { createClock, offsetMillis } from '../../../sdks/typescript/src/core/clock.ts';
import { isRecord } from '../../../sdks/typescript/src/core/parse.ts';

let dir = '';
const file = () => join(dir, 'offset');

beforeEach(() => {
	dir = mkdtempSync(join(tmpdir(), 'oa-clock-'));
});

afterEach(() => rmSync(dir, { recursive: true, force: true }));

const near = (value: number, expected: number, within = 400): boolean => Math.abs(value - expected) <= within;

/** The cases of the clock file, shared with the personal agent's tests: the text of a file, and the seconds it adds. */
const CASES_FILE = join(import.meta.dirname, '..', '..', 'clock-file-cases.json');

function clockFileCases(): { text: string; seconds: number }[] {
	const parsed: unknown = JSON.parse(readFileSync(CASES_FILE, 'utf8'));
	const cases = isRecord(parsed) ? parsed['cases'] : undefined;
	if (!Array.isArray(cases) || cases.length === 0) throw new Error('implementations/clock-file-cases.json has no cases');
	return cases.map((entry: unknown) => {
		if (!isRecord(entry) || typeof entry['text'] !== 'string' || typeof entry['seconds'] !== 'number') {
			throw new Error(`a case of the clock file is not { text, seconds }: ${JSON.stringify(entry)}`);
		}
		return { text: entry['text'], seconds: entry['seconds'] };
	});
}

test('the offset is what implementations/clock-file-cases.json says it is, for every case', () => {
	const cases = clockFileCases();
	for (const { text, seconds } of cases) assert.equal(offsetMillis(text), seconds * 1000, JSON.stringify(text));
});

describe('the real clock with an offset file', () => {
	test('a file that is absent, empty, unreadable, or not a whole number adds nothing', () => {
		for (const setup of [() => undefined, () => writeFileSync(file(), ''), () => writeFileSync(file(), 'soon')]) {
			setup();
			assert.ok(near(createClock(file()).now(), Date.now(), 100));
		}
		assert.ok(near(createClock(dir).now(), Date.now(), 100));
		assert.ok(near(createClock().now(), Date.now(), 100));
	});

	test('the seconds in the file are added to the real time, and a change of the file is followed within a second', async () => {
		writeFileSync(file(), '3600\n');
		const clock = createClock(file());
		assert.ok(near(clock.now(), Date.now() + 3_600_000, 100));
		writeFileSync(file(), '-60');
		await new Promise((resolve) => setTimeout(resolve, 400));
		assert.ok(near(clock.now(), Date.now() - 60_000, 100));
		writeFileSync(file(), 'nonsense');
		await new Promise((resolve) => setTimeout(resolve, 400));
		assert.ok(near(clock.now(), Date.now(), 100));
	});

	test('a timer an hour away fires within two seconds of the file being moved past it, and not before', async () => {
		writeFileSync(file(), '0');
		const clock = createClock(file());
		let fired = 0;
		clock.at(clock.now() + 3_600_000, () => (fired += 1));
		await new Promise((resolve) => setTimeout(resolve, 700));
		assert.equal(fired, 0);
		writeFileSync(file(), '3590');
		await new Promise((resolve) => setTimeout(resolve, 1000));
		assert.equal(fired, 0);
		writeFileSync(file(), '3601');
		const moved = Date.now();
		for (let waited = 0; fired === 0 && waited < 2500; waited += 20) await new Promise((resolve) => setTimeout(resolve, 20));
		assert.equal(fired, 1);
		assert.ok(Date.now() - moved < 2000, `fired after ${Date.now() - moved} ms`);
	});

	test('a sleep ends when the clock has passed it, and a cancelled timer never runs', async () => {
		writeFileSync(file(), '0');
		const clock = createClock(file());
		let ran = false;
		clock.at(clock.now() + 100, () => (ran = true)).cancel();
		const started = Date.now();
		await clock.sleep(120);
		assert.ok(Date.now() - started >= 100);
		assert.equal(ran, false);
		const long = clock.sleep(3_600_000);
		writeFileSync(file(), '3700');
		await long;
	});

	test('timers run in the order of their instants, and one that is already due runs at once', async () => {
		const clock = createClock();
		const order: number[] = [];
		const base = clock.now();
		clock.at(base + 60, () => order.push(2));
		clock.at(base + 30, () => order.push(1));
		clock.at(base - 1, () => order.push(0));
		await new Promise((resolve) => setTimeout(resolve, 150));
		assert.deepEqual(order, [0, 1, 2]);
	});
});
