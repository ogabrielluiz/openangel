import { createServer } from 'node:http';
import type { IncomingHttpHeaders, IncomingMessage, Server, ServerResponse } from 'node:http';

export type Request = {
	readonly method: string;
	readonly path: string;
	readonly query: string;
	readonly headers: IncomingHttpHeaders;
};

export type Reply = {
	readonly status: number;
	readonly type: string;
	readonly headers: Readonly<Record<string, string>>;
	readonly body: string;
};

export type Route = {
	readonly method: 'GET' | 'POST';
	readonly path: string;
	readonly run: (request: Request) => Promise<Reply>;
};

/**
 * What a surface says when it cannot answer: a page for a customer, JSON for the check. Every way a request can be
 * turned away is here, so a surface cannot forget one.
 */
export type Errors = {
	notFound(): Reply;
	notAllowed(allow: string): Reply;
	failed(): Reply;
	/** A post that another site caused. */
	fromElsewhere(): Reply;
	/** A request that names a host other than the one Bento listens on. */
	wrongAddress(): Reply;
};

/** Routes that answer in one voice, and the errors in that voice. */
export type Surface = { readonly routes: readonly Route[]; readonly errors: Errors };

export type Refusal = 'wrong-address' | 'from-elsewhere';

/** The host of `OA_LISTEN_ADDR` as given, and the port the server listens on. */
export type Own = { readonly name: string; readonly port: number };

/**
 * The names a request may call Bento by. A browser leaves the port out of `Host` and `Origin` when it is 80, and the
 * check sends `OA_LISTEN_ADDR` as given, so with port 80 both are Bento's own.
 */
function ownHosts({ name, port }: Own): readonly string[] {
	return port === 80 ? [name, `${name}:80`] : [`${name}:${port}`];
}

/**
 * The one rule for where a request may come from, applied by the server to every request before any route runs, so
 * a route added later is covered without saying so.
 * - The `Host` must be the address Bento listens on, as it was given, or with port 80 left out as a browser leaves it.
 *   A page on another site that has taken the
 *   address of Bento would otherwise be one site with it to the browser, and could read what Bento holds.
 * - Anything but a GET or a HEAD must come from here. A browser says so with `Sec-Fetch-Site`, and when it is present
 *   it decides alone: `same-origin` is from here, any other value is from elsewhere, and `Origin` is not looked at.
 *   Bento's own pages ask for no referrer, and then the browser sends `Origin: null` with their posts too.
 *   Only when `Sec-Fetch-Site` is absent does `Origin` decide, as an older browser says it that way: it must be
 *   Bento's own, and `null` is not. A request with neither header is not from a browser that says so, and is let
 *   through: the check and plain tools send neither.
 * The return of a person from their agent is a GET and is not turned away: it acts only with the session cookie of
 * the browser that started the attempt.
 */
export function refusalOf(request: Request, own: Own): Refusal | null {
	const hosts = ownHosts(own);
	const host = request.headers.host;
	if (host === undefined || !hosts.includes(host)) return 'wrong-address';
	if (request.method === 'GET' || request.method === 'HEAD') return null;
	const site = request.headers['sec-fetch-site'];
	if (site !== undefined) return site === 'same-origin' ? null : 'from-elsewhere';
	const origin = request.headers.origin;
	return origin !== undefined && !hosts.some((name) => origin === `http://${name}`) ? 'from-elsewhere' : null;
}

export function json(status: number, body: Readonly<Record<string, unknown>>, extra: Readonly<Record<string, string>> = {}): Reply {
	return {
		status,
		type: 'application/json',
		headers: { 'cache-control': 'no-store', ...extra },
		body: JSON.stringify(body),
	};
}

function splitTarget(target: string): { path: string; query: string } {
	const cut = target.indexOf('?');
	return cut < 0 ? { path: target, query: '' } : { path: target.slice(0, cut), query: target.slice(cut + 1) };
}

export type ServerOptions = {
	/** The surfaces that answer their own routes. */
	readonly surfaces: readonly Surface[];
	/** The surface that answers its own routes, and also a path no surface owns, in its own voice. */
	readonly unmatched: Surface;
	/** The host of `OA_LISTEN_ADDR` as given, with no port: the port is the one the server listens on. */
	readonly hostName: string;
	readonly log: (message: string) => void;
};

/** The surface that owns a path, or the one that answers a path nobody owns. */
function ownerOf(options: ServerOptions, path: string): Surface {
	return [...options.surfaces, options.unmatched].find((surface) => surface.routes.some((route) => route.path === path)) ?? options.unmatched;
}

/** The route that answers a request, or the reply that says why none does. */
function routeFor(owner: Surface, request: Request): Route | Reply {
	const onPath = owner.routes.filter((route) => route.path === request.path);
	if (onPath.length === 0) return owner.errors.notFound();
	return onPath.find((candidate) => candidate.method === request.method) ?? owner.errors.notAllowed(onPath.map((candidate) => candidate.method).join(', '));
}

function send(res: ServerResponse, reply: Reply): void {
	res.writeHead(reply.status, { 'content-type': reply.type, 'content-length': Buffer.byteLength(reply.body), ...reply.headers });
	res.end(reply.body);
}

async function handle(options: ServerOptions, req: IncomingMessage, res: ServerResponse): Promise<void> {
	const { path, query } = splitTarget(req.url ?? '/');
	req.resume();
	const request: Request = { method: req.method ?? '', path, query, headers: req.headers };
	const owner = ownerOf(options, path);
	const refusal = refusalOf(request, { name: options.hostName, port: req.socket.localPort ?? 0 });
	if (refusal !== null) return send(res, refusal === 'wrong-address' ? owner.errors.wrongAddress() : owner.errors.fromElsewhere());
	const route = routeFor(owner, request);
	if (!('run' in route)) return send(res, route);
	try {
		send(res, await route.run(request));
	} catch (error) {
		options.log(`request failed: ${error instanceof Error ? error.message : String(error)}`);
		send(res, owner.errors.failed());
	}
}

export function createHttpServer(options: ServerOptions): Server {
	return createServer((req, res) => {
		handle(options, req, res).catch((error: unknown) => {
			options.log(`response failed: ${error instanceof Error ? error.message : String(error)}`);
			res.destroy();
		});
	});
}

export function listen(server: Server, host: string, port: number): Promise<number> {
	return new Promise((resolvePort, reject) => {
		server.once('error', reject);
		server.listen(port, host, () => {
			const address = server.address();
			resolvePort(typeof address === 'object' && address !== null ? address.port : port);
		});
	});
}
