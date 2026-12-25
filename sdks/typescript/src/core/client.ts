import type { Origin } from './origin.ts';
import { attemptEnded } from './model.ts';
import type { Decides, ReadReply } from './model.ts';
import { fail, ok, parsePermissionResponse, parseRequestCreated, parseTokenResponse } from './parse.ts';
import type { Parsed, RequestCreated } from './parse.ts';
import type { Clock } from './clock.ts';
import type { Instant } from './time.ts';

export type Asking = {
	readonly question: string;
	readonly purpose: string;
};

export type ClientOptions = {
	readonly origin: Origin;
	readonly clientId: string;
	readonly clientSecret: string;
	readonly account: string;
	readonly lastsSeconds: number;
	readonly stopWithinSeconds: number;
	readonly asking: Asking;
	readonly timeoutMs: number;
	readonly clock: Clock;
	readonly shutdown?: AbortSignal;
};

/** A read with `request` is the first read of an attempt, and nothing of it is sent from `decideBy`. */
export type ReadQuery =
	| { readonly kind: 'request'; readonly handle: string; readonly decideBy: Instant }
	| { readonly kind: 'received'; readonly version: number };

export type RequestReply =
	| ({ readonly kind: 'created' } & RequestCreated)
	| { readonly kind: 'unusable'; readonly reason: string };

export type PersonalAgentClient = {
	/** The personal agent's origin in the one form that its returns use, or `null` when it was refused. */
	readonly issuer: string | null;
	createRequest(): Promise<RequestReply>;
	readPermission(id: string, query: ReadQuery): Promise<ReadReply>;
	connectUrl(handle: string): string;
};

type Reply = { readonly status: number; readonly body: unknown };

const MAX_BODY_BYTES = 262_144;

export function formEncode(value: string): string {
	return new URLSearchParams({ v: value }).toString().slice(2);
}

export function basicHeader(clientId: string, secret: string): string {
	const pair = `${formEncode(clientId)}:${formEncode(secret)}`;
	return `Basic ${Buffer.from(pair, 'utf8').toString('base64')}`;
}

async function readCapped(response: Response): Promise<Uint8Array> {
	const chunks: Uint8Array[] = [];
	let size = 0;
	if (response.body === null) return new Uint8Array();
	for await (const chunk of response.body) {
		size += chunk.byteLength;
		if (size > MAX_BODY_BYTES) throw new Error('body is too large');
		chunks.push(chunk);
	}
	return Buffer.concat(chunks);
}

export async function send(url: string, init: RequestInit, parseStatus: number, signal: AbortSignal): Promise<Parsed<Reply>> {
	try {
		const response = await fetch(url, { ...init, redirect: 'manual', signal });
		if (response.status !== parseStatus) {
			await response.body?.cancel();
			return ok({ status: response.status, body: undefined });
		}
		const text = new TextDecoder('utf-8', { fatal: true }).decode(await readCapped(response));
		let body: unknown;
		try {
			body = JSON.parse(text);
		} catch {
			return fail('body is not JSON');
		}
		return ok({ status: response.status, body });
	} catch (error) {
		return fail(error instanceof Error ? `${error.name}: ${error.message}` : 'request failed');
	}
}

type CachedToken = { readonly value: string; readonly expiresAtMs: number };

function refusedClient(reason: string): PersonalAgentClient {
	const unusable = { kind: 'unusable', reason: `origin refused: ${reason}` } as const;
	return { issuer: null, createRequest: async () => unusable, readPermission: async () => unusable, connectUrl: () => '' };
}

export function createClient(options: ClientOptions): PersonalAgentClient {
	const { timeoutMs, clock, asking } = options;
	if (options.origin.kind === 'refused') return refusedClient(options.origin.reason);
	const origin = options.origin;
	const authorization = basicHeader(options.clientId, options.clientSecret);
	let cached: CachedToken | undefined;

	function limit(): AbortSignal {
		const timeout = AbortSignal.timeout(timeoutMs);
		return options.shutdown === undefined ? timeout : AbortSignal.any([timeout, options.shutdown]);
	}

	async function fetchToken(base: string): Promise<Parsed<string>> {
		const started = clock.now();
		const reply = await send(
			`${base}/openangel/token`,
			{
				method: 'POST',
				headers: {
					authorization,
					'content-type': 'application/x-www-form-urlencoded',
					accept: 'application/json',
				},
				body: 'grant_type=client_credentials',
			},
			200,
			limit(),
		);
		if (!reply.ok) return fail(`token request: ${reply.error}`);
		if (reply.value.status !== 200) return fail(`token request: status ${reply.value.status}`);
		const token = parseTokenResponse(reply.value.body);
		if (!token.ok) return fail(`token request: ${token.error}`);
		cached = { value: token.value.accessToken, expiresAtMs: started + token.value.expiresInSeconds * 1000 };
		return ok(token.value.accessToken);
	}

	async function currentToken(base: string): Promise<Parsed<string>> {
		if (cached !== undefined && clock.now() < cached.expiresAtMs) return ok(cached.value);
		return fetchToken(base);
	}

	async function authorized(
		path: string,
		init: RequestInit,
		successStatus: number,
		attempt?: Decides,
	): Promise<Parsed<Reply>> {
		const over = (): boolean => attempt !== undefined && attemptEnded(attempt, clock.now());
		let renewed = false;
		for (;;) {
			if (over()) return fail('decideBy came');
			const token = await currentToken(origin.url);
			if (!token.ok) return fail(token.error);
			if (over()) return fail('decideBy came');
			const reply = await send(
				`${origin.url}${path}`,
				{ ...init, headers: { ...init.headers, authorization: `Bearer ${token.value}`, accept: 'application/json' } },
				successStatus,
				limit(),
			);
			if (!reply.ok) return reply;
			if (reply.value.status === 401 && !renewed) {
				cached = undefined;
				renewed = true;
				continue;
			}
			return reply;
		}
	}

	async function createRequest(): Promise<RequestReply> {
		const body = JSON.stringify({
			question: asking.question,
			purpose: asking.purpose,
			account: options.account,
			lastsSeconds: options.lastsSeconds,
			stopWithinSeconds: options.stopWithinSeconds,
		});
		const reply = await authorized(
			'/openangel/permissions',
			{ method: 'POST', headers: { 'content-type': 'application/json' }, body },
			201,
		);
		if (!reply.ok) return { kind: 'unusable', reason: reply.error };
		if (reply.value.status !== 201) return { kind: 'unusable', reason: `request: status ${reply.value.status}` };
		const created = parseRequestCreated(reply.value.body);
		if (!created.ok) return { kind: 'unusable', reason: `request: ${created.error}` };
		return { kind: 'created', ...created.value };
	}

	async function readPermission(id: string, query: ReadQuery): Promise<ReadReply> {
		const member = query.kind === 'request' ? `request=${query.handle}` : `received=${query.version}`;
		const attempt = query.kind === 'request' ? query : undefined;
		const reply = await authorized(`/openangel/permissions/${encodeURIComponent(id)}?${member}`, { method: 'GET' }, 200, attempt);
		if (!reply.ok) return { kind: 'unusable', reason: reply.error };
		if (reply.value.status === 404) return { kind: 'not-found' };
		if (reply.value.status !== 200) return { kind: 'unusable', reason: `read: status ${reply.value.status}` };
		const body = parsePermissionResponse(reply.value.body);
		return body.ok ? body.value : { kind: 'unusable', reason: `read: ${body.error}` };
	}

	function connectUrl(handle: string): string {
		return `${origin.given}/openangel/connect/${handle}`;
	}

	return { issuer: origin.url, createRequest, readPermission, connectUrl };
}
