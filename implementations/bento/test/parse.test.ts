import assert from 'node:assert/strict';
import { test } from 'node:test';
import { ASKING } from '../src/asking.ts';
import { parseConfig } from '../src/config.ts';
import {
	isLine,
	parseAnswer,
	parsePermissionResponse,
	parseRequestCreated,
	parseReturnQuery,
	parseTokenResponse,
} from '../../../sdks/typescript/src/core/parse.ts';
import type { Held, Permission } from '../../../sdks/typescript/src/core/model.ts';
import { parseStateFile, serializePermission } from '../src/state-file.ts';
import { formatInstant, parseInstant } from '../../../sdks/typescript/src/core/time.ts';
import { recordedBody, withAnswer } from '../support/wire.ts';

const body = recordedBody;

test('a time is in UTC with a capital Z, with or without one to three digits of fraction, and nothing else', () => {
	assert.equal(parseInstant('2026-12-02T12:00:05Z'), Date.parse('2026-12-02T12:00:05Z'));
	assert.equal(parseInstant('2026-12-02T12:00:05.25Z'), Date.parse('2026-12-02T12:00:05.250Z'));
	const bad = [
		'2026-12-02T12:00:05+00:00', '2026-12-02T12:00:05z', '2026-12-02t12:00:05Z', '2026-12-02 12:00:05Z',
		'2026-02-30T00:00:00Z', '2026-12-02T24:00:00Z', '2026-12-02T12:00:60Z', '2026-12-02T12:00Z',
		'2026-12-02T12:00:05.Z', '2026-12-02', 'x', '', '2026-12-02T12:00:05.0004Z', '2026-12-02T12:00:05.000000Z',
	];
	for (const text of bad) assert.equal(parseInstant(text), undefined, text);
	assert.equal(formatInstant(Date.parse('2026-12-02T12:00:05Z')), '2026-12-02T12:00:05Z');
	assert.equal(formatInstant(Date.parse('2026-12-02T12:00:05.250Z')), '2026-12-02T12:00:05.250Z');
});

test('a line has one visible character, no controls, no separators, no direction marks', () => {
	assert.equal(isLine('a', 500), true);
	assert.equal(isLine(' a ', 500), true);
	const refused = [
		'', ' ', ' ', '　', 'a\nb', 'a\rb', 'a\tb', 'a\u0000b', 'a\u001Fb', 'a\u007Fb', 'a\u0085b', 'a\u009Fb',
		'a b', 'a b', 'a؜b', 'a‎b', 'a‏b', 'a‪b', 'a‮b', 'a⁦b', 'a⁩b',
	];
	for (const text of refused) assert.equal(isLine(text, 500), false, JSON.stringify(text));
	assert.equal(isLine(7, 500), false);
	assert.equal(isLine('x'.repeat(500), 500), true);
	assert.equal(isLine('x'.repeat(501), 500), false);
	assert.equal(isLine('\u{1F35C}'.repeat(500), 500), true);
	assert.equal(isLine('\u{1F35C}'.repeat(501), 500), false);
});

test('a recorded read parses into the held answer', () => {
	assert.deepEqual(parsePermissionResponse(body('bento-first-read')), {
		ok: true,
		value: {
			kind: 'answer',
			answer: { text: 'I like Thai curries and noodle soups for lunch.', version: 1, useBy: Date.parse('2026-12-02T12:00:05Z') },
		},
	});
	assert.deepEqual(parsePermissionResponse(body('bento-reads-empty')), { ok: true, value: { kind: 'nothing' } });
	assert.deepEqual(parsePermissionResponse(body('bento-reads-revoked')), { ok: true, value: { kind: 'revoked' } });
	assert.deepEqual(parsePermissionResponse(body('tiffin-reads-expired')), { ok: true, value: { kind: 'expired' } });
});

test('status settles a read first: revoked and expired need nothing else in the body', () => {
	assert.deepEqual(parsePermissionResponse({ status: 'revoked' }), { ok: true, value: { kind: 'revoked' } });
	assert.deepEqual(parsePermissionResponse({ status: 'expired', answer: 7, askBy: 'x' }), { ok: true, value: { kind: 'expired' } });
});

test('a 200 breaks the contract when it lacks the shape of section 3', () => {
	const good = body('tiffin-first-read');
	const answer = (patch: Record<string, unknown>) => withAnswer(good, patch);
	const broken: unknown[] = [
		null, [], 'text', 7,
		{ ...good, status: 'pending' }, { ...good, status: undefined },
		{ ...good, question: 1 }, { ...good, purpose: undefined },
		{ ...good, askBy: undefined }, { ...good, askBy: '2026-12-01T12:01:00+00:00' }, { ...good, askBy: 5 },
		{ ...good, answer: undefined }, { ...good, answer: 'text' }, { ...good, answer: [] },
		answer({ text: '' }), answer({ text: '   ' }), answer({ text: 'a\nb' }), answer({ text: 'a‮b' }),
		answer({ text: 'x'.repeat(1001) }), answer({ text: 5 }), answer({ text: undefined }),
		answer({ version: 0 }), answer({ version: 1.5 }), answer({ version: '1' }), answer({ version: -1 }),
		answer({ version: 2 ** 60 }), answer({ version: undefined }),
		answer({ useBy: '2026-12-01T12:00:20+00:00' }), answer({ useBy: 'soon' }), answer({ useBy: undefined }),
		answer({ useBy: '2026-12-01T12:01:00.001Z' }),
	];
	for (const candidate of broken) {
		assert.equal(parsePermissionResponse(candidate).ok, false, JSON.stringify(candidate));
	}
	assert.equal(parsePermissionResponse(answer({ useBy: '2026-12-01T12:01:00Z' })).ok, true);
	assert.equal(parsePermissionResponse(answer({ text: 'x'.repeat(1000) })).ok, true);
});

test('a 200 ignores members the contract does not name', () => {
	const parsed = parsePermissionResponse({ ...body('bento-first-read'), extra: { nested: true }, other: 1 });
	assert.equal(parsed.ok, true);
	assert.equal(parseAnswer({ text: 't', version: 1, useBy: '2026-12-02T12:00:05Z', note: 'x' }).ok, true);
});

test('a 201 breaks the contract when request is not a handle or decideBy is not a time', () => {
	assert.deepEqual(parseRequestCreated(body('bento-asks')), {
		ok: true,
		value: { handle: 'r_AAAAAAAAAAc', decideBy: Date.parse('2026-12-01T12:15:00Z') },
	});
	const bad: unknown[] = [
		null, [], { decideBy: '2026-12-01T12:15:00Z' }, { request: 'r_1' },
		{ request: 'r 1', decideBy: '2026-12-01T12:15:00Z' }, { request: 'r/1', decideBy: '2026-12-01T12:15:00Z' },
		{ request: '', decideBy: '2026-12-01T12:15:00Z' }, { request: 'r'.repeat(129), decideBy: '2026-12-01T12:15:00Z' },
		{ request: 7, decideBy: '2026-12-01T12:15:00Z' }, { request: 'r_1', decideBy: 'soon' },
		{ request: 'r_1', decideBy: '2026-12-01T12:15:00+00:00' }, { request: 'r_1', decideBy: 7 },
	];
	for (const candidate of bad) assert.equal(parseRequestCreated(candidate).ok, false, JSON.stringify(candidate));
	assert.equal(parseRequestCreated({ request: 'r'.repeat(128), decideBy: '2026-12-01T12:15:00Z' }).ok, true);
});

test('a token response needs a bearer token and expires_in', () => {
	assert.deepEqual(parseTokenResponse(body('bento-token')), {
		ok: true,
		value: { accessToken: 'oa_at_AAAAAAAAAAQ', expiresInSeconds: 3600 },
	});
	const bad: unknown[] = [
		null, [], {}, { access_token: 'a', token_type: 'Bearer' }, { access_token: 'a', token_type: 'mac', expires_in: 5 },
		{ access_token: '', token_type: 'Bearer', expires_in: 5 }, { access_token: 'a b', token_type: 'Bearer', expires_in: 5 },
		{ access_token: 'a', token_type: 'Bearer', expires_in: 0 }, { access_token: 'a', token_type: 'Bearer', expires_in: '5' },
	];
	for (const candidate of bad) assert.equal(parseTokenResponse(candidate).ok, false, JSON.stringify(candidate));
	assert.equal(parseTokenResponse({ access_token: 'a', token_type: 'bearer', expires_in: 5 }).ok, true);
});

test('a return carries iss and request once, and permission at most once, and both ids are shaped as handles', () => {
	const named = 'iss=https%3A%2F%2Fpersonal-agent.example';
	const iss = 'https://personal-agent.example';
	const yes = { ok: true, value: { iss, request: 'r_1', permission: 'p_1' } };
	assert.deepEqual(parseReturnQuery(`${named}&request=r_1&permission=p_1`), yes);
	assert.deepEqual(parseReturnQuery(`${named}&request=r_1`), { ok: true, value: { iss, request: 'r_1', permission: null } });
	assert.deepEqual(parseReturnQuery(`permission=p_1&request=r_1&${named}&state=revoked&text=hi&permission2=x`), yes);
	for (const query of ['request=r_1&permission=p_1', `${named}&${named}&request=r_1`]) {
		assert.equal(parseReturnQuery(query).ok, false, query);
	}
	const bad = [
		'', 'permission=p_1', 'request=', 'request=r_1&request=r_1', 'request=r_1&request=r_2&permission=p_1',
		'request=r_1&permission=p_1&permission=p_1', 'request=r_1&permission=', 'request=r_1&permission',
		'request=r_1&permission=p%201', 'request=r_1&permission=p+1', `request=r_1&permission=${'p'.repeat(129)}`,
		'request=r.1&permission=p_1', 'request=r_1&permission=p/1',
	];
	for (const query of bad) assert.equal(parseReturnQuery(`${named}&${query}`).ok, false, query);
	assert.equal(parseReturnQuery(`${named}&request=r_1&permission=${'p'.repeat(128)}`).ok, true);
	assert.equal(parseReturnQuery(undefined).ok, false);
});

const ENV: Record<string, string> = {
	OA_PERSONAL_AGENT_URL: 'http://127.0.0.1:8787',
	OA_CLIENT_ID: 'bento',
	OA_CLIENT_SECRET: 'secret',
	OA_ACCOUNT: 'ana@mail.example',
	OA_LASTS_SECONDS: '60',
	OA_STOP_WITHIN_SECONDS: '15',
	OA_LISTEN_ADDR: '127.0.0.1:4310',
	OA_STATE_PATH: '/tmp/oa-state.json',
};

test('the environment gives a typed configuration', () => {
	assert.deepEqual(parseConfig(ENV), {
		ok: true,
		value: {
			origin: { kind: 'allowed', url: 'http://127.0.0.1:8787', given: 'http://127.0.0.1:8787' },
			clientId: 'bento',
			clientSecret: 'secret',
			account: 'ana@mail.example',
			asking: ASKING,
			lastsSeconds: 60,
			stopWithinSeconds: 15,
			listenHost: '127.0.0.1',
			listenName: '127.0.0.1',
			listenPort: 4310,
			statePath: '/tmp/oa-state.json',
			factsPath: '/tmp/oa-state.json.facts',
			scheduler: false,
			pauseSeconds: 60,
			clockOffsetFile: undefined,
		},
	});
	const ipv6 = parseConfig({ ...ENV, OA_LISTEN_ADDR: '[::1]:4310', OA_PERSONAL_AGENT_URL: 'http://[::1]:8787' });
	assert.equal(ipv6.ok && ipv6.value.listenHost, '::1');
	assert.equal(ipv6.ok && ipv6.value.listenName, '[::1]');
	assert.deepEqual(ipv6.ok && ipv6.value.origin, { kind: 'allowed', url: 'http://[::1]:8787', given: 'http://[::1]:8787' });
});

test('the three BENTO_ variables: the scheduler is on only for on, the pause defaults to 60, and the offset file is optional', () => {
	const parsed = (patch: Record<string, string>) => {
		const result = parseConfig({ ...ENV, ...patch });
		if (!result.ok) throw new Error(result.error);
		return result.value;
	};
	for (const value of ['', 'off', 'ON', 'true', '1', ' on']) assert.equal(parsed({ BENTO_SCHEDULER: value }).scheduler, false, value);
	assert.equal(parsed({ BENTO_SCHEDULER: 'on' }).scheduler, true);
	assert.equal(parsed({ BENTO_PAUSE_SECONDS: '5' }).pauseSeconds, 5);
	assert.equal(parsed({ BENTO_PAUSE_SECONDS: '' }).pauseSeconds, 60);
	for (const bad of ['0', '-1', '1.5', 'x', '1e3', ' 5', '99999999']) {
		assert.equal(parseConfig({ ...ENV, BENTO_PAUSE_SECONDS: bad }).ok, false, bad);
	}
	assert.equal(parsed({ BENTO_CLOCK_OFFSET_FILE: '/tmp/offset' }).clockOffsetFile, '/tmp/offset');
	assert.equal(parsed({ BENTO_CLOCK_OFFSET_FILE: '' }).clockOffsetFile, undefined);
});

test('each variable is required, and the periods run from 1 to 2592000', () => {
	for (const name of Object.keys(ENV)) {
		const rest = Object.fromEntries(Object.entries(ENV).filter(([key]) => key !== name));
		assert.equal(parseConfig(rest).ok, false, name);
		assert.equal(parseConfig({ ...ENV, [name]: '' }).ok, false, name);
	}
	assert.equal(parseConfig(undefined).ok, false);
	for (const bad of ['0', '-1', '2592001', '1.5', 'x', '1e3', ' 5']) {
		assert.equal(parseConfig({ ...ENV, OA_LASTS_SECONDS: bad }).ok, false, bad);
		assert.equal(parseConfig({ ...ENV, OA_STOP_WITHIN_SECONDS: bad }).ok, false, bad);
	}
	for (const good of ['1', '2592000']) assert.equal(parseConfig({ ...ENV, OA_LASTS_SECONDS: good }).ok, true, good);
	for (const bad of ['a\nb', ' ', 'x'.repeat(201)]) assert.equal(parseConfig({ ...ENV, OA_ACCOUNT: bad }).ok, false, bad);
	assert.equal(parseConfig({ ...ENV, OA_ACCOUNT: 'x'.repeat(200) }).ok, true);
	for (const bad of ['4310', ':4310', '127.0.0.1:x', '127.0.0.1:70000']) {
		assert.equal(parseConfig({ ...ENV, OA_LISTEN_ADDR: bad }).ok, false, bad);
	}
});

test('an origin that is neither HTTPS nor loopback is refused, but the agent still starts', () => {
	for (const url of ['http://example.com', 'http://10.0.0.5:80', 'http://localhost:8787', 'ftp://127.0.0.1', 'nonsense', 'https://a.example/path']) {
		const parsed = parseConfig({ ...ENV, OA_PERSONAL_AGENT_URL: url });
		assert.equal(parsed.ok && parsed.value.origin.kind, 'refused', url);
	}
	for (const url of ['https://personal-agent.example', 'http://127.0.0.1:1', 'http://127.1.2.3:9', 'http://[::1]:5']) {
		const parsed = parseConfig({ ...ENV, OA_PERSONAL_AGENT_URL: url });
		assert.equal(parsed.ok && parsed.value.origin.kind, 'allowed', url);
	}
});

test('the state file keeps the text plain and round-trips every state', () => {
	const useBy = Date.parse('2026-12-02T12:00:05Z');
	const permission = {
		id: 'p_1',
		held: { kind: 'active' as const, text: 'He said "no" to \\ nuts', version: 3, useBy },
		received: 3,
	};
	const text = serializePermission(permission);
	assert.ok(text.endsWith('\nHe said "no" to \\ nuts'));
	assert.deepEqual(parseStateFile(text), { ok: true, value: permission });
	const held: Held[] = [{ kind: 'expired', over: false }, { kind: 'expired', over: true }, { kind: 'cleared' }, { kind: 'revoked' }];
	for (const one of held) {
		const value: Permission = { id: 'p_1', held: one, received: 2 };
		const written = serializePermission(value);
		assert.equal(written.includes('\n'), false);
		assert.deepEqual(parseStateFile(written), { ok: true, value });
	}
});

test('a state file that is not exactly what the agent writes is refused', () => {
	const good = serializePermission({ id: 'p_1', held: { kind: 'cleared' }, received: 1 });
	const active = serializePermission({ id: 'p_1', held: { kind: 'active', text: 't', version: 1, useBy: 1000 }, received: 1 });
	const header = (patch: Record<string, unknown>): string => JSON.stringify({ ...JSON.parse(good), ...patch });
	const bad: unknown[] = [
		undefined, '', 'not json', '[]', header({ format: 2 }), header({ id: 'p 1' }), header({ over: 'no' }),
		header({ received: -1 }), header({ received: 1.5 }), header({ held: { kind: 'none' } }), header({ held: { kind: 'x' } }),
		header({ held: { kind: 'revoked' }, over: false }), header({ over: true }), `${good}\nstray text`, active.split('\n')[0],
		active.replace('\nt', '\n'), active.replace('\nt', '\na\nb'), active.replace('"over":false', '"over":true'),
		active.replace('"received":1', '"received":0'), active.replace('"version":1', '"version":0'),
	];
	for (const candidate of bad) assert.equal(parseStateFile(candidate).ok, false, String(candidate));
});

test('the question and the purpose the agent asks with are lines of at most 500 code points', () => {
	assert.equal(isLine(ASKING.question, 500), true);
	assert.equal(isLine(ASKING.purpose, 500), true);
});

test('question and purpose overrides are a pair of nonblank lines with Unicode bounds', () => {
	const question = '🍲'.repeat(500);
	const purpose = 'Plan weekday lunches';
	const parsed = parseConfig({ ...ENV, OA_QUESTION: question, OA_PURPOSE: purpose });
	assert.equal(parsed.ok, true);
	if (parsed.ok) assert.deepEqual(parsed.value.asking, { question, purpose });

	assert.equal(parseConfig({ ...ENV, OA_QUESTION: question }).ok, false);
	assert.equal(parseConfig({ ...ENV, OA_PURPOSE: purpose }).ok, false);
	for (const invalid of ['', ' ', 'first\nsecond', '🍲'.repeat(501), 5]) {
		assert.equal(parseConfig({ ...ENV, OA_QUESTION: invalid, OA_PURPOSE: purpose }).ok, false);
		assert.equal(parseConfig({ ...ENV, OA_QUESTION: question, OA_PURPOSE: invalid }).ok, false);
	}
});
