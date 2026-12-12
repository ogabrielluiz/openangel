import assert from 'node:assert/strict';
import { chmod, link, mkdir, mkdtemp, readdir, readFile, rm, symlink, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import type { TestContext } from 'node:test';
import { parseOrigin } from '../src/config.ts';
import type { Permission } from '../../../sdks/typescript/src/core/model.ts';
import { createRecoveryStore } from '../src/recovery-store.ts';
import { serializePermission } from '../src/state-file.ts';
import { testClock } from '../support/clock.ts';

const clock = testClock('2026-12-01T12:00:00Z');
const TEXT = 'I prefer noodles at lunch.';
const active = {
	id: 'p_1',
	received: 2,
	held: { kind: 'active', text: TEXT, version: 2, useBy: clock.now() + 60_000 },
} satisfies Permission;

async function fixture(t: TestContext) {
	const dir = await mkdtemp(join(tmpdir(), 'oa-repair-'));
	const stateDir = join(dir, 'state');
	const statePath = join(stateDir, 'current');
	const factsPath = join(dir, 'facts', 'current');
	await mkdir(stateDir);
	t.after(async () => {
		await chmod(stateDir, 0o700);
		await rm(dir, { recursive: true, force: true });
	});
	const config = {
		origin: parseOrigin('http://127.0.0.1:8000'),
		clientId: 'company', account: 'owner',
		asking: { question: 'What should we serve?', purpose: 'Plan lunch' },
		statePath, factsPath,
	};
	const open = () => createRecoveryStore(config, clock);
	const temporary = join(stateDir, 'current.12345678-1234-1234-1234-123456789abc.tmp');
	return { dir, stateDir, statePath, factsPath, open, temporary };
}

test('saving an answer keeps its text only in state and leaves no temporary files', async (t) => {
	const { stateDir, statePath, factsPath, open } = await fixture(t);
	const store = await open();
	assert.equal(await store.load(), null);
	await store.save(active, false);
	assert.ok((await readFile(statePath, 'utf8')).includes(TEXT));
	assert.equal((await readFile(factsPath, 'utf8')).includes(TEXT), false);
	assert.deepEqual(await readdir(stateDir), ['current']);
	assert.deepEqual(await readdir(dirname(factsPath)), ['current']);
	assert.deepEqual(await (await open()).load(), active);
});

for (const held of [
	{ kind: 'revoked' },
	{ ...active.held, version: 3, text: 'A different text.' },
] satisfies Permission['held'][]) {
	test(`a blocked ${held.kind} save keeps the receipt and loses both answers`, async (t) => {
		const { stateDir, statePath, factsPath, open } = await fixture(t);
		const store = await open();
		await store.save(active, false);
		const next: Permission = { ...active, received: 3, held };
		await chmod(stateDir, 0o500);
		try {
			await assert.rejects(store.save(next, false), /cannot persist recipient state/);
			const state = await readFile(statePath, 'utf8');
			assert.equal(state.includes(TEXT) || state.includes('A different text.'), false);
			assert.deepEqual(await readdir(stateDir), ['current']);
			assert.deepEqual(await readdir(dirname(factsPath)), ['current']);
		} finally {
			await chmod(stateDir, 0o700);
		}
		const expected = held.kind === 'active' ? { ...next, held: { kind: 'expired', over: false } } : next;
		assert.deepEqual(await (await open()).load(), expected);
	});
}

test('a partial state record is repaired from facts and refused if those facts are missing', async (t) => {
	const { statePath, factsPath, open } = await fixture(t);
	const store = await open();
	await store.save(active, false);
	const cleared: Permission = { ...active, held: { kind: 'cleared' } };
	await store.save(cleared, false);
	const partial = serializePermission(active).slice(0, -7);
	await writeFile(statePath, partial);
	assert.deepEqual(await (await open()).load(), cleared);
	assert.equal(await readFile(statePath, 'utf8'), serializePermission(cleared));

	await rm(factsPath);
	await writeFile(statePath, partial);
	await assert.rejects((await open()).load(), /cannot recover recipient state/);
	assert.equal(await readFile(statePath, 'utf8'), partial);
});

const localExpiry: Permission = { ...active, held: { kind: 'expired', over: false } };

test('invalid state loses its text with trusted facts and stays quarantined without them', async (t) => {
	const { stateDir, statePath, factsPath, open } = await fixture(t);
	const store = await open();
	for (const invalid of [`${serializePermission(active)}\nextra line`, `{"format":1,"text":"${TEXT}"`]) {
		await store.save(active, false);
		await writeFile(statePath, invalid);
		assert.deepEqual(await (await open()).load(), localExpiry);
		assert.equal(await readFile(statePath, 'utf8'), serializePermission(localExpiry));
		assert.deepEqual(await readdir(stateDir), ['current']);

		await rm(factsPath);
		await writeFile(statePath, invalid);
		await assert.rejects((await open()).load(), /cannot recover recipient state/);
		assert.equal(await readFile(statePath, 'utf8'), invalid);
	}
});

test('every truncated state recovers without text, including a valid shorter answer', async (t) => {
	const { statePath, factsPath, open } = await fixture(t);
	const store = await open();
	for (const original of [active, localExpiry]) {
		await store.save(original, false);
		const state = await readFile(statePath);
		const facts = await readFile(factsPath);
		for (let n = 0; n < state.length; n += 1) {
			await writeFile(factsPath, facts);
			await writeFile(statePath, state.subarray(0, n));
			assert.deepEqual(await (await open()).load(), localExpiry, `${original.held.kind} at byte ${n}`);
			assert.equal(await readFile(statePath, 'utf8'), serializePermission(localExpiry));
		}
		await writeFile(factsPath, facts);
		await writeFile(statePath, state);
		assert.deepEqual(await (await open()).load(), original);
	}
});

test('every truncated current record blocks recovery without touching the answer', async (t) => {
	const { statePath, factsPath, open } = await fixture(t);
	await (await open()).save(active, false);
	const facts = await readFile(factsPath);
	const state = await readFile(statePath);
	for (let n = 0; n < facts.length; n += 1) {
		await writeFile(factsPath, facts.subarray(0, n));
		await assert.rejects((await open()).load(), /cannot recover recipient state/, `facts at byte ${n}`);
		assert.deepEqual(await readFile(statePath), state);
	}
	await writeFile(factsPath, facts);
	assert.deepEqual(await (await open()).load(), active);
});

const cases: { name: string; expected: Permission | null }[] = [
	{ name: 'revoked', expected: { ...active, held: { kind: 'revoked' } } },
	{ name: 'cleared', expected: { ...active, held: { kind: 'cleared' } } },
	{ name: 'ended', expected: { ...active, held: { kind: 'expired', over: true } } },
	{ name: 'interrupted read', expected: null },
	{ name: 'lost active payload', expected: localExpiry },
];

for (const { name, expected } of cases) {
	test(`blocked startup repair redacts ${name} state and recovers after permissions return`, async (t) => {
		const { stateDir, statePath, factsPath, open, temporary } = await fixture(t);
		const store = await open();
		await store.save(active, false);
		if (expected === null) await store.beginRead();
		else if (name !== 'lost active payload') await store.save(expected, false);
		const facts = await readFile(factsPath);
		const stale = serializePermission({ ...active, held: { ...active.held, text: `${TEXT} Previously.` } });
		const unrelated = join(stateDir, 'unrelated');
		await writeFile(unrelated, 'keep');
		for (const writable of [false, true]) {
			await writeFile(factsPath, facts);
			await writeFile(statePath, stale, { mode: 0o600 });
			await writeFile(temporary, stale, { mode: 0o600 });
			await chmod(statePath, writable ? 0o600 : 0o400);
			await chmod(temporary, writable ? 0o600 : 0o400);
			await chmod(stateDir, 0o500);
			try {
				if (writable && expected === null) {
					assert.equal(await (await open()).load(), null);
				} else {
					await assert.rejects((await open()).load(), /cannot recover recipient state/);
				}
				assert.equal((await readFile(statePath, 'utf8')).includes(TEXT), !writable);
				assert.equal((await readFile(temporary, 'utf8')).includes(TEXT), !writable);
				assert.equal(await readFile(unrelated, 'utf8'), 'keep');
			} finally {
				await chmod(stateDir, 0o700);
				await chmod(statePath, 0o600);
				await chmod(temporary, 0o600);
			}
			assert.deepEqual(await (await open()).load(), expected);
			await assert.rejects(readFile(temporary), { code: 'ENOENT' });
		}
	});
}

test('untrusted recovery data and linked temporary files are left untouched', async (t) => {
	const { dir, statePath, factsPath, open, temporary } = await fixture(t);
	const stale = serializePermission(active);
	const store = await open();
	await writeFile(temporary, stale);
	await assert.rejects(store.load(), /cannot recover recipient state/);
	assert.equal(await readFile(temporary, 'utf8'), stale);
	await rm(temporary);

	await store.save(active, false);
	const facts = await readFile(factsPath);
	await writeFile(factsPath, '{');
	await writeFile(temporary, stale);
	await assert.rejects(store.load(), /cannot recover recipient state/);
	assert.equal(await readFile(statePath, 'utf8'), stale);
	assert.equal(await readFile(temporary, 'utf8'), stale);
	await writeFile(factsPath, facts);
	await rm(temporary);

	const unrelated = join(dir, 'unrelated');
	await writeFile(unrelated, stale);
	for (const makeLink of [link, symlink]) {
		await makeLink(unrelated, temporary);
		await assert.rejects(store.load(), /cannot recover recipient state/);
		assert.equal(await readFile(temporary, 'utf8'), stale);
		assert.equal(await readFile(unrelated, 'utf8'), stale);
		await rm(temporary);
	}
});

test('a blocked facts directory keeps the receipt when recovery loses an answer', async (t) => {
	const { statePath, factsPath, open } = await fixture(t);
	const store = await open();
	for (const damage of ['missing', 'changed']) {
		await store.save(active, false);
		if (damage === 'missing') await rm(statePath);
		else await writeFile(statePath, `${serializePermission(active)} changed`);
		await chmod(dirname(factsPath), 0o500);
		try {
			await assert.rejects((await open()).load(), /cannot recover recipient state/);
		} finally {
			await chmod(dirname(factsPath), 0o700);
		}
		await assert.rejects(readFile(statePath), { code: 'ENOENT' });
		await writeFile(statePath, serializePermission(active));
		assert.deepEqual(await (await open()).load(), localExpiry);
		assert.equal(await readFile(statePath, 'utf8'), serializePermission(localExpiry));
	}
});

test('a linked temporary file blocks startup without blocking independent cleanup', async (t) => {
	const { dir, statePath, factsPath, open, temporary } = await fixture(t);
	const store = await open();
	const other = join(dir, 'other');
	const owned = join(dirname(factsPath), 'current.12345678-1234-1234-1234-123456789abc.tmp');
	const revoked: Permission = { ...active, held: { kind: 'revoked' } };
	await store.save(revoked, false);
	await writeFile(other, 'keep');
	for (const makeLink of [link, symlink]) {
		await writeFile(statePath, serializePermission(active));
		await writeFile(owned, serializePermission(active));
		await makeLink(other, temporary);
		await assert.rejects((await open()).load(), /cannot recover recipient state/);
		assert.equal(await readFile(statePath, 'utf8'), serializePermission(revoked));
		await assert.rejects(readFile(owned), { code: 'ENOENT' });
		assert.equal(await readFile(temporary, 'utf8'), 'keep');
		assert.equal(await readFile(other, 'utf8'), 'keep');
		await rm(temporary);
		assert.deepEqual(await (await open()).load(), revoked);
	}
});
