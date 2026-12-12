import { createHash, randomBytes } from 'node:crypto';
import { send } from './core/client.ts';
import { parseOrigin } from './core/origin.ts';
import { isHandle, isRecord } from './core/parse.ts';
import { parseInstant } from './core/time.ts';

export class OpenAngelError extends Error {
	override name = 'OpenAngelError';
}

export class Credentials {
	readonly issuer: string;
	readonly returnAddress: string;
	readonly clientId: string;
	readonly #secret: string;

	constructor(issuer: string, returnAddress: string, clientId: string, clientSecret: string) {
		if (!isHandle(clientId) || typeof clientSecret !== 'string' || !clientSecret || !clientSecret.isWellFormed()) {
			throw new OpenAngelError('Invalid company credentials.');
		}
		this.issuer = issuer;
		this.returnAddress = returnAddress;
		this.clientId = clientId;
		this.#secret = clientSecret;
		Object.freeze(this);
	}

	get clientSecret(): string {
		return this.#secret;
	}
}

export type Discovery = { readonly issuer: string; readonly version: '0.2'; readonly canRegister: boolean };

type Attempt = {
	readonly registration: string;
	readonly session: string;
	readonly expires: number;
	readonly verifier: string;
};

const PROFILE = '/openangel/registrations';
const APPROVE = '/openangel/register/';
const PROOF = /^[A-Za-z0-9_-]{43}$/;

function addresses(issuer: string, address: string): void {
	const source = parseOrigin(issuer);
	if (source.kind !== 'allowed' || issuer !== source.url) throw new OpenAngelError('Invalid personal agent origin.');
	let target: URL;
	try {
		target = new URL(address);
	} catch {
		throw new OpenAngelError('Invalid return address.');
	}
	if (address.length > 1024 || address !== target.origin + target.pathname || target.origin === issuer ||
		parseOrigin(target.origin).kind !== 'allowed' || (issuer.startsWith('https:') && target.protocol !== 'https:') ||
		target.pathname === '/' || target.pathname.includes('//') || /[^a-zA-Z0-9._~/-]/.test(target.pathname)) {
		throw new OpenAngelError('Invalid return address.');
	}
}

export function sessionKey(session: string): string {
	if (typeof session !== 'string' || !session.trim() || !session.isWellFormed()) {
		throw new OpenAngelError('A signed-in session is required.');
	}
	return createHash('sha256').update(session).digest('hex');
}

export function returnQuery(address: string, callback: string, fields: readonly string[]): URLSearchParams | undefined {
	if (typeof callback !== 'string' || callback.length > 4096 || !callback.startsWith(address + '?') || callback.includes('#')) return;
	const query = new URLSearchParams(callback.slice(address.length + 1));
	for (const name of query.keys()) {
		if (!fields.includes(name) || query.getAll(name).length !== 1) return;
	}
	return query;
}

async function request(url: string, body?: object): Promise<Record<string, unknown>> {
	const init: RequestInit = body === undefined ? { method: 'GET' } : {
		method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body),
	};
	const status = body === undefined ? 200 : 201;
	const reply = await send(url, init, status, AbortSignal.timeout(5000));
	if (!reply.ok || reply.value.status !== status || !isRecord(reply.value.body)) {
		throw new OpenAngelError(body === undefined ? 'Discovery failed.' : 'Registration failed.');
	}
	return reply.value.body;
}

export class Registration {
	readonly issuer: string;
	readonly returnAddress: string;
	#opening = false;
	#pending?: Attempt;
	#timer?: NodeJS.Timeout;

	constructor(issuer: string, returnAddress: string) {
		addresses(issuer, returnAddress);
		this.issuer = issuer;
		this.returnAddress = returnAddress;
		Object.freeze(this);
	}

	credentials(clientId: string, clientSecret: string): Credentials {
		return new Credentials(this.issuer, this.returnAddress, clientId, clientSecret);
	}

	async discover(): Promise<Discovery> {
		const base = this.issuer;
		const doc = await request(base + '/openangel/discovery');
		const info = doc.registration;
		if (doc.issuer !== base || doc.version !== '0.2' ||
			doc.tokenEndpoint !== base + '/openangel/token' || doc.permissionsEndpoint !== base + '/openangel/permissions' ||
			doc.connectEndpoint !== base + '/openangel/connect/' ||
			(info !== null && (!isRecord(info) || info.profile !== 'owner-approval-v1' ||
				info.endpoint !== base + PROFILE || info.approvalEndpoint !== base + APPROVE || info.challengeMethod !== 'S256'))) {
			throw new OpenAngelError('Unexpected issuer or discovery endpoints.');
		}
		return { issuer: base, version: '0.2', canRegister: info !== null };
	}

	async startRegistration(session: string): Promise<string> {
		const key = sessionKey(session);
		if (this.#opening) throw new OpenAngelError('Registration is already starting.');
		this.#opening = true;
		clearTimeout(this.#timer);
		this.#pending = undefined;
		try {
			if (!(await this.discover()).canRegister) throw new OpenAngelError('Owner registration is disabled.');
			const verifier = randomBytes(32).toString('base64url');
			const codeChallenge = createHash('sha256').update(verifier).digest('base64url');
			const { registration, decideBy } = await request(this.issuer + PROFILE, {
				returnAddress: this.returnAddress, codeChallenge,
			});
			const deadline = typeof decideBy === 'string' ? parseInstant(decideBy) : undefined;
			if (typeof registration !== 'string' || !PROOF.test(registration) || deadline === undefined || deadline <= Date.now()) {
				throw new OpenAngelError('Invalid or expired registration.');
			}
			const expires = Math.min(deadline, Date.now() + 600_000);
			this.#pending = { registration, verifier, expires, session: key };
			this.#timer = setTimeout(() => { this.#pending = undefined; }, expires - Date.now()).unref();
			return this.issuer + APPROVE + registration;
		} finally {
			this.#opening = false;
		}
	}

	async finishRegistration(session: string, callback: string): Promise<Credentials | null> {
		const attempt = this.#pending;
		const params = returnQuery(this.returnAddress, callback, ['registration', 'iss', 'code']);
		const code = params?.get('code') ?? null;
		if (!params || !attempt || Date.now() >= attempt.expires || attempt.session !== sessionKey(session) ||
			params.get('iss') !== this.issuer || params.get('registration') !== attempt.registration ||
			(code !== null && !PROOF.test(code))) {
			throw new OpenAngelError('Unrecognized registration return.');
		}
		this.#pending = undefined;
		clearTimeout(this.#timer);
		if (code === null) return null;
		const { clientId, clientSecret } = await request(this.issuer + PROFILE + '/' + attempt.registration + '/exchange', {
			returnAddress: this.returnAddress, code, codeVerifier: attempt.verifier,
		});
		if (typeof clientId !== 'string' || typeof clientSecret !== 'string') throw new OpenAngelError('Invalid credential response.');
		return this.credentials(clientId, clientSecret);
	}
}
