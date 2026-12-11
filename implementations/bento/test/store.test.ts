import assert from 'node:assert/strict';
import { mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, test } from 'node:test';
import type { Permission } from '../src/model.ts';
import { createStore } from '../src/store.ts';
import { serializePermission } from '../src/state-file.ts';

const NOW = Date.parse('2026-12-01T12:00:00Z');
const TEXT = 'I like Thai curries and noodle soups for lunch.';
let dir = '';
let path = '';
let warnings: string[] = [];

const held: Permission = {
	id: 'p_1',
	held: { kind: 'active', text: TEXT, version: 2, useBy: NOW + 60_000 },
	received: 2,
};

beforeEach(() => {
	dir = mkdtempSync(join(tmpdir(), 'oa-store-'));
	path = join(dir, 'state.json');
	warnings = [];
});

afterEach(() => rmSync(dir, { recursive: true, force: true }));

const store = () => createStore(path, (message) => warnings.push(message));

test('a missing file is no permission', async () => {
	assert.equal(await store().load(), null);
});

test('saving writes the text as plain characters and leaves no other file', async () => {
	await store().save(held);
	assert.ok(readFileSync(path, 'utf8').includes(TEXT));
	assert.deepEqual(readdirSync(dir), ['state.json']);
	assert.deepEqual(await store().load(), held);
});

test('replacing the state takes the text out of the file in the same write', async () => {
	await store().save(held);
	await store().save({ ...held, held: { kind: 'cleared' } });
	assert.equal(readFileSync(path, 'utf8').includes(TEXT), false);
	assert.deepEqual(readdirSync(dir), ['state.json']);
});

test('a revoked permission, its version, and over survive a load', async () => {
	const revoked: Permission = { id: 'p_1', held: { kind: 'revoked' }, received: 7 };
	await store().save(revoked);
	assert.deepEqual(await store().load(), revoked);
});

test('temporary files left by a crash are removed, with any text in them', async () => {
	const stale = join(dir, 'state.json.12345678-1234-1234-1234-123456789abc.tmp');
	writeFileSync(stale, serializePermission(held));
	const unrelated = join(dir, 'other.tmp');
	writeFileSync(unrelated, 'keep');
	await store().load();
	assert.deepEqual(readdirSync(dir), ['other.tmp']);
});

test('a state file that is not valid is removed, with its text, and the agent starts empty', async () => {
	writeFileSync(path, `${serializePermission(held)}\nextra line`);
	assert.equal(await store().load(), null);
	assert.deepEqual(readdirSync(dir), []);
	assert.equal(warnings.length, 1);
	writeFileSync(path, `{"format":1,"text":"${TEXT}"`);
	assert.equal(await store().load(), null);
	assert.deepEqual(readdirSync(dir), []);
});

test('a failed write leaves no temporary file', async () => {
	await store().save(held);
	const failing = createStore(join(dir, 'state.json', 'inside'), () => undefined);
	await assert.rejects(failing.save(held));
	assert.deepEqual(readdirSync(dir).filter((name) => name.endsWith('.tmp')), []);
});

test('a crash in the middle of the write in place leaves no text, and a file the next start discards', async () => {
	const facts: Permission = { ...held, held: { kind: 'expired', over: false } };
	const written = serializePermission(facts);
	assert.equal(written.includes(TEXT), false);
	assert.equal(written.includes('\n'), false);
	for (let length = 0; length < written.length; length += 1) {
		writeFileSync(path, written.slice(0, length));
		assert.equal(await store().load(), null, `${length} of ${written.length} characters`);
		assert.deepEqual(readdirSync(dir), []);
	}
	writeFileSync(path, written);
	assert.deepEqual(await store().load(), facts);
});
