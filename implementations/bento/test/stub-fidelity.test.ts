import assert from 'node:assert/strict';
import { readdirSync } from 'node:fs';
import { after, before, test } from 'node:test';
import { testClock } from '../support/clock.ts';
import { startStub } from '../support/stub.ts';
import type { Stub } from '../support/stub.ts';
import { loadExchange, recordedHandle, recordedPermissionId, recordedText, WIRE_DIR } from '../support/wire.ts';

const clock = testClock('2026-12-01T12:00:00Z');
const bentoRequest = recordedHandle('bento-asks');
const tiffinRequest = recordedHandle('tiffin-asks');
const laterRequest = recordedHandle('bento-asks-again');
const bentoPermission = recordedPermissionId('bento-first-read');
const tiffinPermission = recordedPermissionId('tiffin-first-read');
let stub: Stub;
const replayed = new Set<string>();

before(async () => {
	stub = await startStub({
		now: clock.now,
		companies: ['bento', 'tiffin'],
		handles: [bentoRequest, tiffinRequest, laterRequest],
		permissionIds: [bentoPermission, tiffinPermission],
	});
});

after(() => stub.close());

async function replay(id: string): Promise<void> {
	replayed.add(id);
	const { request, response } = loadExchange(id);
	const body = request.body === null ? undefined : typeof request.body === 'string' ? request.body : JSON.stringify(request.body);
	const reply = await fetch(`${stub.origin}${request.path}`, {
		method: request.method,
		headers: request.headers,
		body,
		redirect: 'manual',
	});
	assert.equal(reply.status, response.status, `${id}: status`);
	for (const [name, value] of Object.entries(response.headers)) {
		assert.equal(reply.headers.get(name), value, `${id}: header ${name}`);
	}
	assert.deepEqual(await reply.json(), response.body, `${id}: body`);
}

test('the stub answers every recorded exchange with the recorded status, headers, and body', async () => {
	clock.set('2026-12-01T12:00:00Z');
	for (const id of ['bento-token', 'tiffin-token', 'bento-asks', 'tiffin-asks']) await replay(id);
	const bento = stub.approve(bentoRequest, { mode: 'keepCurrent', text: recordedText('bento-first-read') });
	const tiffin = stub.approve(tiffinRequest, { mode: 'shareOnce', text: recordedText('tiffin-first-read') });
	const iss = `iss=${encodeURIComponent(stub.origin)}`;
	assert.equal(bento.query, `${iss}&request=${bentoRequest}&permission=${bentoPermission}`);
	assert.equal(tiffin.query, `${iss}&request=${tiffinRequest}&permission=${tiffinPermission}`);

	clock.set('2026-12-01T12:00:05Z');
	for (const id of ['bento-wrong-request', 'bento-no-query', 'bento-first-read', 'tiffin-first-read', 'tiffin-reads-bento-id']) {
		await replay(id);
	}

	clock.set('2026-12-01T12:00:10Z');
	await replay('bento-acknowledges');
	assert.equal(stub.revise(bentoPermission, recordedText('bento-reads-version-2')), 2);
	await replay('bento-reads-version-2');
	stub.setAside(bentoPermission);
	await replay('bento-reads-empty');

	clock.set('2026-12-01T12:01:00Z');
	await replay('tiffin-reads-expired');
	stub.revoke(bentoPermission);
	await replay('bento-reads-revoked');
	await replay('bento-asks-again');
	assert.equal(stub.decline(laterRequest), `${iss}&request=${laterRequest}`);
});

test('every recorded exchange was replayed against the stub', () => {
	const recorded = readdirSync(WIRE_DIR).map((name) => name.replace(/\.json$/, ''));
	assert.deepEqual([...replayed].sort(), recorded.sort());
});
