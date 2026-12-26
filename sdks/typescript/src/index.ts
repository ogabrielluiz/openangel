import { createAgent, type Agent } from './core/agent.ts';
import { createClient } from './core/client.ts';
import { createClock } from './core/clock.ts';
import { isOver, report } from './core/model.ts';
import { parseOrigin } from './core/origin.ts';
import { isLine } from './core/parse.ts';
import { startScheduler } from './core/scheduler.ts';
import { receipts } from './receipt.js';
import { Credentials, OpenAngelError, Registration, returnQuery, sessionKey } from './registration.js';

export { Credentials, OpenAngelError } from './registration.js';
export type { Discovery } from './registration.js';

export type RecipientOptions = {
	readonly account: string;
	readonly question: string;
	readonly purpose: string;
	readonly factsPath: string;
	readonly lastsSeconds?: number;
	readonly stopWithinSeconds?: number;
	readonly autoRefresh?: boolean;
};

export type Snapshot = {
	readonly connected: boolean;
	readonly state: 'none' | 'active' | 'cleared' | 'expired' | 'revoked';
	readonly attempt: 'none' | 'open';
	readonly paragraph: string | null;
	readonly version: number | null;
	readonly useBy: string | null;
};

export type ReturnResult = 'connected' | 'not-shared' | 'refused' | 'waiting' | 'ignored';
export type SyncResult = 'updated' | 'unchanged' | 'cleared' | 'permission-expired' | 'revoked'
	| 'unreachable' | 'not-connected' | 'refused';

export interface Recipient {
	start(session: string): Promise<string>;
	finish(session: string, callback: string): Promise<ReturnResult>;
	current(): Promise<Snapshot>;
	sync(): Promise<SyncResult>;
	close(): Promise<void>;
}

function checkInput(text: string, limit: number): void {
	if (!isLine(text, limit) || /\p{Default_Ignorable_Code_Point}/u.test(text)) {
		throw new OpenAngelError('Invalid account, question or purpose.');
	}
}

export class OpenAngel extends Registration {
	async recipient(credentials: Credentials, options: RecipientOptions): Promise<Recipient> {
		if (!(credentials instanceof Credentials) || credentials.issuer !== this.issuer ||
			credentials.returnAddress !== this.returnAddress) {
			throw new OpenAngelError('Credentials belong to another app or issuer.');
		}
		const { account, question, purpose, factsPath, lastsSeconds = 2592000, stopWithinSeconds = 86400, autoRefresh = true } = options;
		checkInput(account, 200);
		checkInput(question, 500);
		checkInput(purpose, 500);
		const minimum = this.issuer.startsWith('http:') ? 1 : 3600;
		for (const seconds of [lastsSeconds, stopWithinSeconds]) {
			if (!Number.isSafeInteger(seconds) || seconds < minimum || seconds > 2592000) {
				throw new OpenAngelError('Invalid sharing period.');
			}
		}
		const { issuer, returnAddress, clientId, clientSecret } = credentials;
		const store = await receipts(factsPath, [issuer, returnAddress, clientId, account, question, purpose, lastsSeconds, stopWithinSeconds]);
		const clock = createClock();
		const client = createClient({
			origin: parseOrigin(issuer), clientId, clientSecret, account, asking: { question, purpose },
			lastsSeconds, stopWithinSeconds, timeoutMs: 3000, clock,
		});
		let starting = false;
		let browser = '';
		const warn = () => {};
		const agent = createAgent({ ...store, client, clock, warn, newSession: () => browser });
		await agent.ready();
		const scheduler = startScheduler({ agent, clock, pauseMs: 60000, stopWithinMs: stopWithinSeconds * 1000, autoRefresh, warn });
		let runtime: { agent: Agent; scheduler: typeof scheduler } | undefined = { agent, scheduler };
		const pending = new Set<Promise<unknown>>();

		async function use<T>(operation: (active: Agent) => Promise<T>): Promise<T> {
			if (!runtime) throw new OpenAngelError('This recipient is closed.');
			const work = operation(runtime.agent);
			pending.add(work);
			try {
				return await work;
			} finally {
				pending.delete(work);
			}
		}

		return {
			start: (session) => use(async (active) => {
				if (starting) throw new OpenAngelError('A question is already starting.');
				starting = true;
				try {
					browser = sessionKey(session);
					if ((await active.view()).attempt.kind !== 'none') throw new OpenAngelError('A question is pending.');
					const result = await active.connect();
					if (result.outcome === 'connected') throw new OpenAngelError('An active permission already exists.');
					if (result.outcome !== 'started') throw new OpenAngelError('Could not start a permission request.');
					if ((await active.view()).attempt.kind !== 'awaiting-browser') throw new OpenAngelError('The decision window has closed.');
					return result.goTo;
				} finally {
					starting = false;
					browser = '';
				}
			}),
			finish: (session, callback) => use(async (active) => {
				const query = returnQuery(returnAddress, callback, ['iss', 'request', 'permission']);
				if (!query) return 'ignored';
				return (await active.handleReturn([sessionKey(session)], query.toString())).outcome;
			}),
			sync: () => use(async (active) => (await active.sync()).outcome),
			current: () => use(async (active) => {
				const { permission, attempt, now } = await active.view();
				return { ...report(permission, attempt, now), connected: permission !== null && !isOver(permission) };
			}),
			async close() {
				const live = runtime;
				if (!live) return;
				runtime = undefined;
				live.scheduler.stop();
				await Promise.allSettled(pending);
				await live.scheduler.idle();
				await live.agent.close();
			},
		};
	}
}
