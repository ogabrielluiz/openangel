import { ASKING } from './asking.ts';
import type { Asking } from './client.ts';
import { fail, isLine, isRecord, ok } from './parse.ts';
import type { Parsed } from './parse.ts';

export type Origin =
	| { readonly kind: 'allowed'; readonly url: string; readonly given: string }
	| { readonly kind: 'refused'; readonly reason: string; readonly given: string };

export type Config = {
	readonly origin: Origin;
	readonly clientId: string;
	readonly clientSecret: string;
	readonly account: string;
	readonly asking: Asking;
	readonly lastsSeconds: number;
	readonly stopWithinSeconds: number;
	readonly listenHost: string;
	/** The host of `OA_LISTEN_ADDR` as given, brackets of an IPv6 address kept, with no port. A request must name it. */
	readonly listenName: string;
	readonly listenPort: number;
	readonly statePath: string;
	readonly factsPath: string;
	/** `BENTO_SCHEDULER=on`: the agent reads again on its own. */
	readonly scheduler: boolean;
	/** `BENTO_PAUSE_SECONDS`: how long the scheduler waits before it reads again when there is no answer to hold. */
	readonly pauseSeconds: number;
	/** `BENTO_CLOCK_OFFSET_FILE`: a file whose whole number of seconds is added to the real time. */
	readonly clockOffsetFile: string | undefined;
};

export const DEFAULT_PAUSE_SECONDS = 60;

const MAX_PERIOD_SECONDS = 2_592_000;
const MAX_ACCOUNT_CODE_POINTS = 200;
const MAX_ASKING_CODE_POINTS = 500;

function required(env: Record<string, unknown>, name: string): Parsed<string> {
	const value = env[name];
	return typeof value === 'string' && value !== '' ? ok(value) : fail(`${name} is not set`);
}

function optional(env: Record<string, unknown>, name: string): string | undefined {
	const value = env[name];
	return typeof value === 'string' && value !== '' ? value : undefined;
}

function period(env: Record<string, unknown>, name: string): Parsed<number> {
	const text = required(env, name);
	if (!text.ok) return fail(text.error);
	const seconds = Number(text.value);
	if (!/^\d+$/.test(text.value) || seconds < 1 || seconds > MAX_PERIOD_SECONDS) {
		return fail(`${name} is not a whole number from 1 to ${MAX_PERIOD_SECONDS}`);
	}
	return ok(seconds);
}

function isLoopback(hostname: string): boolean {
	return hostname === '[::1]' || /^127(\.\d{1,3}){3}$/.test(hostname);
}

/**
 * Scheme, `//`, and a host with its port, and nothing after. The text is not asked of the URL for this, because a `#`
 * or a `?` with nothing after it leaves no trace in the URL. Capitals and a default port are an origin as given,
 * and `goTo` keeps them.
 */
const AS_TYPED = /^[a-z][a-z0-9+.-]*:\/\/[^/\\?#@]+$/i;

export function parseOrigin(text: string): Origin {
	if (/[^\x21-\x7E]/.test(text) || !AS_TYPED.test(text)) return { kind: 'refused', reason: 'not a bare origin', given: text };
	let url: URL;
	try {
		url = new URL(text);
	} catch {
		return { kind: 'refused', reason: 'not a URL', given: text };
	}
	const secure = url.protocol === 'https:' || (url.protocol === 'http:' && isLoopback(url.hostname));
	if (!secure) return { kind: 'refused', reason: 'not HTTPS and not a loopback address', given: text };
	return { kind: 'allowed', url: url.origin, given: text };
}

function parseListenAddr(text: string): Parsed<{ host: string; name: string; port: number }> {
	const cut = text.lastIndexOf(':');
	if (cut <= 0) return fail('OA_LISTEN_ADDR is not host:port');
	const rawHost = text.slice(0, cut);
	const host = rawHost.startsWith('[') && rawHost.endsWith(']') ? rawHost.slice(1, -1) : rawHost;
	const portText = text.slice(cut + 1);
	const port = Number(portText);
	if (!/^\d+$/.test(portText) || port > 65535) return fail('OA_LISTEN_ADDR port is invalid');
	return ok({ host, name: rawHost, port });
}

function pause(env: Record<string, unknown>): Parsed<number> {
	const text = env['BENTO_PAUSE_SECONDS'];
	if (text === undefined || text === '') return ok(DEFAULT_PAUSE_SECONDS);
	if (typeof text !== 'string' || !/^\d{1,7}$/.test(text) || Number(text) < 1) {
		return fail('BENTO_PAUSE_SECONDS is not a whole number of at least 1');
	}
	return ok(Number(text));
}

function parseAsking(env: Record<string, unknown>): Parsed<Asking> {
	const question = env['OA_QUESTION'];
	const purpose = env['OA_PURPOSE'];
	if (question === undefined && purpose === undefined) return ok(ASKING);
	if (!isLine(question, MAX_ASKING_CODE_POINTS) || !isLine(purpose, MAX_ASKING_CODE_POINTS)) {
		return fail('Set OA_QUESTION and OA_PURPOSE together, each to a nonblank line of at most 500 code points');
	}
	return ok({ question, purpose });
}

export function parseConfig(raw: unknown): Parsed<Config> {
	if (!isRecord(raw)) return fail('environment is not a record');
	const url = required(raw, 'OA_PERSONAL_AGENT_URL');
	const clientId = required(raw, 'OA_CLIENT_ID');
	const clientSecret = required(raw, 'OA_CLIENT_SECRET');
	const account = required(raw, 'OA_ACCOUNT');
	const lasts = period(raw, 'OA_LASTS_SECONDS');
	const stopWithin = period(raw, 'OA_STOP_WITHIN_SECONDS');
	const listen = required(raw, 'OA_LISTEN_ADDR');
	const statePath = required(raw, 'OA_STATE_PATH');
	const pauseSeconds = pause(raw);
	if (!url.ok) return fail(url.error);
	if (url.value.endsWith('/')) {
		return fail('OA_PERSONAL_AGENT_URL has a trailing slash, and the test interface says it has none: a link made from it would have two slashes');
	}
	if (!clientId.ok) return fail(clientId.error);
	if (!clientSecret.ok) return fail(clientSecret.error);
	if (!account.ok) return fail(account.error);
	if (!lasts.ok) return fail(lasts.error);
	if (!stopWithin.ok) return fail(stopWithin.error);
	if (!listen.ok) return fail(listen.error);
	if (!statePath.ok) return fail(statePath.error);
	if (!pauseSeconds.ok) return fail(pauseSeconds.error);
	if (!isLine(account.value, MAX_ACCOUNT_CODE_POINTS)) return fail('OA_ACCOUNT is not a line of at most 200 code points');
	const address = parseListenAddr(listen.value);
	if (!address.ok) return fail(address.error);
	const asking = parseAsking(raw);
	if (!asking.ok) return fail(asking.error);
	return ok({
		origin: parseOrigin(url.value),
		clientId: clientId.value,
		clientSecret: clientSecret.value,
		account: account.value,
		asking: asking.value,
		lastsSeconds: lasts.value,
		stopWithinSeconds: stopWithin.value,
		listenHost: address.value.host,
		listenName: address.value.name,
		listenPort: address.value.port,
		statePath: statePath.value,
		factsPath: optional(raw, 'OA_FACTS_PATH') ?? `${statePath.value}.facts`,
		scheduler: raw['BENTO_SCHEDULER'] === 'on',
		pauseSeconds: pauseSeconds.value,
		clockOffsetFile: optional(raw, 'BENTO_CLOCK_OFFSET_FILE'),
	});
}
