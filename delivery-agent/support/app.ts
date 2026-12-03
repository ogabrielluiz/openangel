import { mkdtempSync, readFileSync, existsSync, rmSync } from 'node:fs';
import { request as httpRequest } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { parseConfig } from '../src/config.ts';
import { startService } from '../src/service.ts';
import type { Service } from '../src/service.ts';
import { testClock } from './clock.ts';
import type { TestClock } from './clock.ts';
import { startStub } from './stub.ts';
import type { Mode, Stub } from './stub.ts';
import { recordedCredentials } from './wire.ts';
import { FIRST_TEXT, START } from './world.ts';

export type Page = { readonly status: number; readonly headers: Headers; readonly text: string };

export type App = {
	readonly stub: Stub;
	readonly clock: TestClock;
	readonly service: Service;
	readonly base: string;
	readonly statePath: string;
	readonly warnings: string[];
	get(path: string, headers?: Record<string, string>): Promise<Page>;
	post(path: string, headers?: Record<string, string>): Promise<Page>;
	/** A request with exactly the headers given, `Host` included, which `fetch` would not let a test choose. No cookie is added. */
	raw(method: string, path: string, headers: Record<string, string>): Promise<Page>;
	/** The browser follows a redirect that stays on Bento, and keeps any cookie. */
	text(path: string): Promise<string>;
	/** Starts a connection from the settings page and has the person approve it. Returns the address of the return. */
	approve(mode?: Mode, text?: string): Promise<{ permission: string; handle: string; returnPath: string }>;
	/** Connects all the way through the app's own pages. */
	connected(mode?: Mode, text?: string): Promise<{ permission: string; handle: string }>;
	stateFile(): string | null;
	/** Waits until nothing the service started on its own is under way. The clock does not move meanwhile. */
	idle(): Promise<void>;
	/** Waits for a condition that will become true, and gives up after `ms` of real time. For failures, not for the time a test takes. */
	until(condition: () => boolean, ms?: number): Promise<boolean>;
	cleanup(): Promise<void>;
};

export type AppOptions = {
	readonly env?: Record<string, string>;
	readonly start?: string;
	readonly sleeps?: 'advance' | 'wait';
	readonly decideWithinMs?: number;
};

export async function app(options: AppOptions = {}): Promise<App> {
	const clock = testClock(options.start ?? START, { sleeps: options.sleeps ?? 'wait' });
	const stub = await startStub({ now: clock.now, companies: ['bento'], decideWithinMs: options.decideWithinMs });
	const dir = mkdtempSync(join(tmpdir(), 'oa-app-'));
	const statePath = join(dir, 'state.json');
	const warnings: string[] = [];
	const config = parseConfig({
		OA_PERSONAL_AGENT_URL: stub.origin,
		OA_CLIENT_ID: recordedCredentials('bento').id,
		OA_CLIENT_SECRET: recordedCredentials('bento').secret,
		OA_ACCOUNT: 'ana@mail.example',
		OA_LASTS_SECONDS: '2592000',
		OA_STOP_WITHIN_SECONDS: '86400',
		OA_LISTEN_ADDR: '127.0.0.1:0',
		OA_STATE_PATH: statePath,
		...options.env,
	});
	if (!config.ok) throw new Error(config.error);
	const service = await startService({ config: config.value, clock, log: (message) => warnings.push(message) });
	const base = `http://127.0.0.1:${service.port}`;
	/** The browser's cookies. A cookie set with no value, or with Max-Age=0, is gone. */
	const jar = new Map<string, string>();

	function remember(setCookie: string): void {
		const [pair = '', ...attributes] = setCookie.split(';');
		const cut = pair.indexOf('=');
		const name = pair.slice(0, cut);
		const value = pair.slice(cut + 1);
		const gone = value === '' || attributes.some((attribute) => /^\s*max-age=0$/i.test(attribute));
		if (gone) jar.delete(name);
		else jar.set(name, value);
	}

	async function request(method: string, path: string, headers: Record<string, string>): Promise<Page> {
		const held = [...jar].map(([name, value]) => `${name}=${value}`).join('; ');
		const sent = { ...(held === '' ? {} : { cookie: held }), ...headers };
		const response = await fetch(`${base}${path}`, { method, headers: sent, redirect: 'manual' });
		for (const setCookie of response.headers.getSetCookie()) remember(setCookie);
		return { status: response.status, headers: response.headers, text: await response.text() };
	}

	const self: App = {
		stub,
		clock,
		service,
		base,
		statePath,
		warnings,
		get: (path, headers = {}) => request('GET', path, headers),
		post: (path, headers = {}) => request('POST', path, headers),
		raw: (method, path, headers) =>
			new Promise((resolve, reject) => {
				const sent = httpRequest(`${base}${path}`, { method, headers, setHost: false }, (response) => {
					const chunks: Buffer[] = [];
					response.on('data', (chunk: Buffer) => chunks.push(chunk));
					response.once('end', () => {
						const received = new Headers();
						for (const [name, value] of Object.entries(response.headers)) {
							for (const one of Array.isArray(value) ? value : [value ?? '']) received.append(name, one);
						}
						resolve({ status: response.statusCode ?? 0, headers: received, text: Buffer.concat(chunks).toString('utf8') });
					});
				});
				sent.once('error', reject);
				sent.end();
			}),
		async text(path) {
			return (await self.get(path)).text;
		},
		async approve(mode = 'keepCurrent', text = FIRST_TEXT) {
			const started = await self.post('/settings/connect');
			const goTo = started.headers.get('location') ?? '';
			const handle = goTo.split('/').at(-1) ?? '';
			const { query, permission } = stub.approve(handle, { mode, text });
			return { permission, handle, returnPath: `/settings/return?${query}` };
		},
		async connected(mode = 'keepCurrent', text = FIRST_TEXT) {
			const { permission, handle, returnPath } = await self.approve(mode, text);
			await self.get(returnPath);
			return { permission, handle };
		},
		stateFile: () => (existsSync(statePath) ? readFileSync(statePath, 'utf8') : null),
		idle: () => service.idle(),
		async until(condition, ms = 1500) {
			const end = Date.now() + ms;
			while (Date.now() < end) {
				if (condition()) return true;
				await new Promise((resolve) => setTimeout(resolve, 15));
			}
			return condition();
		},
		async cleanup() {
			await service.stop();
			await stub.close();
			rmSync(dir, { recursive: true, force: true });
		},
	};
	return self;
}
