import { spawn } from 'node:child_process';
import type { ChildProcess } from 'node:child_process';
import { createServer } from 'node:net';
import { join } from 'node:path';

export const MAIN = join(import.meta.dirname, '..', 'src', 'main.ts');

export type Reply = { readonly status: number; readonly body: Record<string, unknown>; readonly cookies: readonly string[] };

export type Running = {
	readonly base: string;
	readonly startedInMs: number;
	readonly process: ChildProcess;
	readonly cookie: { value: string | undefined };
	call(method: string, path: string, cookie?: string | null): Promise<Reply>;
	stop(): Promise<{ code: number | null; signal: NodeJS.Signals | null; inMs: number }>;
};

export type ServiceEnv = Readonly<Record<string, string>>;

export function freePort(): Promise<number> {
	return new Promise((resolve, reject) => {
		const server = createServer();
		server.once('error', reject);
		server.listen(0, '127.0.0.1', () => {
			const address = server.address();
			const port = typeof address === 'object' && address !== null ? address.port : 0;
			server.close(() => resolve(port));
		});
	});
}

export function serviceEnv(origin: string, statePath: string, patch: ServiceEnv = {}): Promise<Record<string, string>> {
	return freePort().then((port) => ({
		OA_PERSONAL_AGENT_URL: origin,
		OA_CLIENT_ID: 'bento',
		OA_CLIENT_SECRET: 'unused',
		OA_ACCOUNT: 'ana@mail.example',
		OA_LASTS_SECONDS: '2592000',
		OA_STOP_WITHIN_SECONDS: '86400',
		OA_LISTEN_ADDR: `127.0.0.1:${port}`,
		OA_STATE_PATH: statePath,
		...patch,
	}));
}

export async function startService(env: Record<string, string>, cwd: string): Promise<Running> {
	const started = Date.now();
	const child = spawn('node', [MAIN], { cwd, stdio: ['ignore', 'ignore', 'pipe'], env: { PATH: process.env['PATH'] ?? '', ...env } });
	const exited = new Promise<{ code: number | null; signal: NodeJS.Signals | null }>((resolve) =>
		child.once('exit', (code, signal) => resolve({ code, signal })),
	);
	const base = `http://${env['OA_LISTEN_ADDR']}`;
	const jar: { value: string | undefined } = { value: undefined };

	async function call(method: string, path: string, cookie?: string | null): Promise<Reply> {
		const sent = cookie === undefined ? jar.value : (cookie ?? undefined);
		const response = await fetch(`${base}${path}`, { method, headers: sent === undefined ? {} : { cookie: sent }, redirect: 'manual' });
		const parsed: unknown = JSON.parse(await response.text());
		if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) throw new Error('response is not a JSON object');
		const cookies = response.headers.getSetCookie();
		const pair = cookies[0]?.split(';')[0];
		if (pair !== undefined) jar.value = pair;
		return { status: response.status, body: { ...parsed }, cookies };
	}

	for (;;) {
		if (child.exitCode !== null) throw new Error(`service exited early with ${child.exitCode}`);
		try {
			if ((await call('GET', '/personalization', null)).status === 200) break;
		} catch {
			await new Promise((resolve) => setTimeout(resolve, 20));
		}
		if (Date.now() - started > 5000) throw new Error('service never became ready');
	}
	return {
		base,
		startedInMs: Date.now() - started,
		process: child,
		cookie: jar,
		call,
		async stop() {
			const asked = Date.now();
			child.kill('SIGTERM');
			return { ...(await exited), inMs: Date.now() - asked };
		},
	};
}
