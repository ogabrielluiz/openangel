import { createServer } from 'node:http';
import type { IncomingMessage, Server, ServerResponse } from 'node:http';
import { isRecord } from '../../../sdks/typescript/src/core/parse.ts';
import { formatInstant } from '../../../sdks/typescript/src/core/time.ts';
import { loadExchange, recordedCredentials, recordedToken } from './wire.ts';

export type Mode = 'keepCurrent' | 'shareOnce';

export type Fault =
	| { readonly kind: 'hang' }
	| { readonly kind: 'status'; readonly status: number }
	| { readonly kind: 'redirect'; readonly location: string }
	| { readonly kind: 'raw'; readonly body: string; readonly contentType?: string }
	| { readonly kind: 'effect'; readonly run: () => void; readonly then?: Fault }
	| { readonly kind: 'slow'; readonly ms: number }
	/** The request is held, once it has arrived and been counted, until `open` settles. */
	| { readonly kind: 'gate'; readonly open: Promise<void> }
	| { readonly kind: 'json'; readonly body: unknown; readonly status?: number };

export type Route = 'token' | 'request' | 'read';

export type Seen = {
	readonly method: string;
	readonly path: string;
	readonly headers: Record<string, string | string[] | undefined>;
	readonly body: string;
};

type Ask = {
	readonly clientId: string;
	readonly question: string;
	readonly purpose: string;
	readonly account: string;
	readonly lastsSeconds: number;
	readonly stopWithinSeconds: number;
	readonly decideByMs: number;
};

type Stored = {
	readonly id: string;
	readonly handle: string;
	readonly ask: Ask;
	readonly mode: Mode;
	readonly askByMs: number | null;
	status: 'active' | 'revoked';
	answer: { text: string; version: number } | null;
	lastVersion: number;
	firstReadAnswered: boolean;
	removed: boolean;
};

export type StubOptions = {
	readonly now: () => number;
	readonly companies: readonly string[];
	readonly handles?: readonly string[];
	readonly permissionIds?: readonly string[];
	readonly decideWithinMs?: number;
};

export type Stub = {
	readonly origin: string;
	readonly seen: Seen[];
	readonly handles: string[];
	approve(handle: string, input: { mode: Mode; text: string }): { query: string; permission: string };
	decline(handle: string): string;
	/** The query of a return from this agent, whatever request and permission it names. */
	back(handle: string, permission?: string): string;
	revise(permission: string, text: string): number;
	setAside(permission: string): void;
	revoke(permission: string): void;
	expireTokens(): void;
	fault(route: Route, fault: Fault): void;
	count(route: Route): number;
	maxConcurrentReads(): number;
	close(): Promise<void>;
};

const PROBLEM_404 = loadExchange('bento-no-query').response;
const DECIDE_WITHIN_MS = 15 * 60 * 1000;
const TOKEN_SECONDS = 3600;

function problem(res: ServerResponse, status: number, title: string, detail: string, extra: Record<string, string> = {}): void {
	res.writeHead(status, { 'cache-control': 'no-store', 'content-type': 'application/problem+json', ...extra });
	res.end(JSON.stringify({ detail, status, title, type: 'about:blank' }));
}

function notFound(res: ServerResponse): void {
	res.writeHead(PROBLEM_404.status, PROBLEM_404.headers);
	res.end(JSON.stringify(PROBLEM_404.body));
}

function json(res: ServerResponse, status: number, body: unknown, extra: Record<string, string> = {}): void {
	res.writeHead(status, { 'cache-control': 'no-store', 'content-type': 'application/json', ...extra });
	res.end(JSON.stringify(body));
}

function readBody(req: IncomingMessage): Promise<string> {
	return new Promise((resolve) => {
		const chunks: Buffer[] = [];
		req.on('data', (chunk: Buffer) => chunks.push(chunk));
		req.on('end', () => resolve(Buffer.concat(chunks).toString('utf8')));
	});
}

function formDecode(value: string): string {
	return new URLSearchParams(`v=${value}`).get('v') ?? '';
}

function basicCredentials(header: string | undefined): { id: string; secret: string } | undefined {
	if (header === undefined || !header.startsWith('Basic ')) return undefined;
	const decoded = Buffer.from(header.slice(6), 'base64').toString('utf8');
	const cut = decoded.indexOf(':');
	if (cut < 0) return undefined;
	return { id: formDecode(decoded.slice(0, cut)), secret: formDecode(decoded.slice(cut + 1)) };
}

function routeOf(req: IncomingMessage): Route {
	if (req.url === '/openangel/token') return 'token';
	return req.method === 'POST' ? 'request' : 'read';
}

export async function startStub(options: StubOptions): Promise<Stub> {
	const { now } = options;
	const secrets = new Map(options.companies.map((id) => [id, recordedCredentials(id).secret]));
	const tokenQueues = new Map(options.companies.map((id) => [id, [recordedToken(id)]]));
	const issued = new Map<string, { clientId: string; expiresAtMs: number }>();
	const asks = new Map<string, Ask>();
	const permissions = new Map<string, Stored>();
	const faults: Record<Route, Fault[]> = { token: [], request: [], read: [] };
	const counts: Record<Route, number> = { token: 0, request: 0, read: 0 };
	const handleQueue = [...(options.handles ?? [])];
	const idQueue = [...(options.permissionIds ?? [])];
	const seen: Seen[] = [];
	const handles: string[] = [];
	const hanging = new Set<ServerResponse>();
	let counter = 0;
	let activeReads = 0;
	let mostReads = 0;

	function applyFault(route: Route, res: ServerResponse): boolean {
		const fault = faults[route].shift();
		if (fault === undefined) return false;
		if (fault.kind === 'effect') {
			fault.run();
			if (fault.then === undefined) return false;
			faults[route].unshift(fault.then);
			return applyFault(route, res);
		}
		if (fault.kind === 'status') problem(res, fault.status, 'Fault', 'Injected fault.');
		else if (fault.kind === 'redirect') {
			res.writeHead(302, { location: fault.location });
			res.end();
		} else if (fault.kind === 'raw') {
			res.writeHead(200, { 'content-type': fault.contentType ?? 'application/json' });
			res.end(fault.body);
		} else if (fault.kind === 'json') json(res, fault.status ?? 200, fault.body);
		else if (fault.kind === 'hang') hanging.add(res);
		return true;
	}

	function company(req: IncomingMessage): string | undefined {
		const bearer = /^Bearer (.+)$/.exec(req.headers.authorization ?? '')?.[1];
		const grant = bearer === undefined ? undefined : issued.get(bearer);
		return grant !== undefined && now() < grant.expiresAtMs ? grant.clientId : undefined;
	}

	function unauthorized(req: IncomingMessage, res: ServerResponse): void {
		problem(res, 401, 'Unauthorized', 'A valid bearer token is required.', {
			'www-authenticate': req.headers.authorization ? 'Bearer error="invalid_token"' : 'Bearer',
		});
	}

	function token(req: IncomingMessage, res: ServerResponse, body: string): void {
		const credentials = basicCredentials(req.headers.authorization);
		if (credentials === undefined || secrets.get(credentials.id) !== credentials.secret) {
			return json(res, 401, { error: 'invalid_client' }, { 'www-authenticate': 'Basic realm="openangel"', pragma: 'no-cache' });
		}
		if (new URLSearchParams(body).get('grant_type') !== 'client_credentials') {
			return json(res, 400, { error: 'unsupported_grant_type' }, { pragma: 'no-cache' });
		}
		counter += 1;
		const value = tokenQueues.get(credentials.id)?.shift() ?? `oa_at_${credentials.id}_${counter}`;
		issued.set(value, { clientId: credentials.id, expiresAtMs: now() + TOKEN_SECONDS * 1000 });
		json(res, 200, { access_token: value, expires_in: TOKEN_SECONDS, token_type: 'Bearer' }, { pragma: 'no-cache' });
	}

	function createRequest(req: IncomingMessage, res: ServerResponse, body: string): void {
		const clientId = company(req);
		if (clientId === undefined) return unauthorized(req, res);
		let parsed: unknown;
		try {
			parsed = JSON.parse(body);
		} catch {
			return problem(res, 400, 'Bad Request', 'The body is not JSON.');
		}
		if (!isRecord(parsed)) return problem(res, 400, 'Bad Request', 'The body is not an object.');
		const { question, purpose, account, lastsSeconds, stopWithinSeconds } = parsed;
		if (
			typeof question !== 'string' ||
			typeof purpose !== 'string' ||
			typeof account !== 'string' ||
			typeof lastsSeconds !== 'number' ||
			typeof stopWithinSeconds !== 'number'
		) {
			return problem(res, 400, 'Bad Request', 'A member is missing or has the wrong type.');
		}
		const handle = handleQueue.shift() ?? `r_stub${asks.size + 1}`;
		const decideByMs = now() + (options.decideWithinMs ?? DECIDE_WITHIN_MS);
		asks.set(handle, { clientId, question, purpose, account, lastsSeconds, stopWithinSeconds, decideByMs });
		handles.push(handle);
		json(res, 201, { decideBy: formatInstant(decideByMs), request: handle });
	}

	function visible(clientId: string, id: string, query: URLSearchParams): Stored | undefined {
		const permission = permissions.get(id);
		if (permission === undefined || permission.removed || permission.ask.clientId !== clientId) return undefined;
		const requests = query.getAll('request');
		const received = query.getAll('received');
		if (requests.length + received.length !== 1) return undefined;
		if (requests[0] !== undefined) {
			if (requests[0] !== permission.handle) return undefined;
			if (!permission.firstReadAnswered && now() >= permission.ask.decideByMs) {
				permission.removed = true;
				return undefined;
			}
			return permission;
		}
		const number = received[0];
		return permission.firstReadAnswered && number !== undefined && /^\d+$/.test(number) ? permission : undefined;
	}

	function read(req: IncomingMessage, res: ServerResponse, id: string, query: URLSearchParams): void {
		const clientId = company(req);
		if (clientId === undefined) return unauthorized(req, res);
		const permission = visible(clientId, id, query);
		if (permission === undefined) return notFound(res);
		if (query.has('request')) permission.firstReadAnswered = true;
		const { question, purpose, stopWithinSeconds } = permission.ask;
		const base = { question, purpose };
		const askBy = permission.askByMs === null ? null : formatInstant(permission.askByMs);
		const at = now();
		if (permission.status === 'revoked') return json(res, 200, { answer: null, askBy, ...base, status: 'revoked' });
		if (permission.askByMs !== null && at >= permission.askByMs) {
			return json(res, 200, { answer: null, askBy, ...base, status: 'expired' });
		}
		if (permission.answer === null) return json(res, 200, { answer: null, askBy, ...base, status: 'active' });
		const useByMs = Math.min(at + stopWithinSeconds * 1000, permission.askByMs ?? Infinity);
		const answer = { text: permission.answer.text, useBy: formatInstant(useByMs), version: permission.answer.version };
		json(res, 200, { answer, askBy, ...base, status: 'active' });
	}

	async function handle(req: IncomingMessage, res: ServerResponse): Promise<void> {
		const body = await readBody(req);
		seen.push({ method: req.method ?? '', path: req.url ?? '', headers: req.headers, body });
		const route = routeOf(req);
		counts[route] += 1;
		const slow = faults[route][0];
		if (slow?.kind === 'slow') {
			faults[route].shift();
			await new Promise((resolve) => setTimeout(resolve, slow.ms));
		}
		if (slow?.kind === 'gate') {
			faults[route].shift();
			await slow.open;
		}
		if (applyFault(route, res)) return;
		if (route === 'read') {
			activeReads += 1;
			mostReads = Math.max(mostReads, activeReads);
			res.once('close', () => (activeReads -= 1));
		}
		const url = new URL(req.url ?? '/', 'http://stub');
		if (url.pathname === '/openangel/token' && req.method === 'POST') return token(req, res, body);
		if (url.pathname === '/openangel/permissions' && req.method === 'POST') return createRequest(req, res, body);
		const match = /^\/openangel\/permissions\/([^/]+)$/.exec(url.pathname);
		if (match?.[1] !== undefined && req.method === 'GET') return read(req, res, match[1], url.searchParams);
		problem(res, 404, 'Not Found', 'Unknown path.');
	}

	const server: Server = createServer((req, res) => void handle(req, res));
	await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
	const address = server.address();
	const port = typeof address === 'object' && address !== null ? address.port : 0;
	const origin = `http://127.0.0.1:${port}`;

	function back(handle: string, permission?: string): string {
		return new URLSearchParams({ iss: origin, request: handle, ...(permission !== undefined && { permission }) }).toString();
	}

	function must(id: string): Stored {
		const permission = permissions.get(id);
		if (permission === undefined) throw new Error(`unknown permission ${id}`);
		return permission;
	}

	return {
		origin,
		seen,
		handles,
		approve(handle, input) {
			const ask = asks.get(handle);
			if (ask === undefined) throw new Error(`unknown request ${handle}`);
			const id = idQueue.shift() ?? `p_stub${permissions.size + 1}`;
			permissions.set(id, {
				id,
				handle,
				ask,
				mode: input.mode,
				askByMs: input.mode === 'shareOnce' ? now() + ask.lastsSeconds * 1000 : null,
				status: 'active',
				answer: { text: input.text, version: 1 },
				lastVersion: 1,
				firstReadAnswered: false,
				removed: false,
			});
			return { query: back(handle, id), permission: id };
		},
		decline: (handle) => back(handle),
		back,
		revise(id, text) {
			const permission = must(id);
			permission.lastVersion += 1;
			permission.answer = { text, version: permission.lastVersion };
			return permission.lastVersion;
		},
		setAside(id) {
			must(id).answer = null;
		},
		revoke(id) {
			const permission = must(id);
			permission.status = 'revoked';
			permission.answer = null;
		},
		expireTokens: () => issued.clear(),
		fault: (route, fault) => void faults[route].push(fault),
		count: (route) => counts[route],
		maxConcurrentReads: () => mostReads,
		close() {
			for (const res of hanging) res.destroy();
			server.closeAllConnections();
			return new Promise((resolve) => server.close(() => resolve()));
		},
	};
}
