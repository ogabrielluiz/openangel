import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createAgent } from '../../../sdks/typescript/src/core/agent.ts';
import type { Agent } from '../../../sdks/typescript/src/core/agent.ts';
import { createClient } from '../../../sdks/typescript/src/core/client.ts';
import { parseOrigin } from '../src/config.ts';
import type { PersonalAgentClient } from '../../../sdks/typescript/src/core/client.ts';
import { createRecoveryStore } from '../src/recovery-store.ts';
import { testClock } from './clock.ts';
import type { TestClock } from './clock.ts';
import { startStub } from './stub.ts';
import type { Mode, Stub } from './stub.ts';
import { loadExchange, recordedAsk, recordedCredentials, recordedText } from './wire.ts';

export const ASK = recordedAsk('bento-asks');
export const FIRST_TEXT = recordedText('bento-first-read');
export const SECOND_TEXT = recordedText('bento-reads-version-2');
export const START = '2026-12-01T12:00:00Z';

export type WorldOptions = {
	readonly lastsSeconds?: number;
	readonly stopWithinSeconds?: number;
	readonly decideWithinMs?: number;
	readonly timeoutMs?: number;
	readonly sleeps?: 'advance' | 'wait';
};

export type World = {
	readonly stub: Stub;
	readonly clock: TestClock;
	readonly statePath: string;
	readonly pauses: readonly number[];
	readonly warnings: string[];
	agent: Agent;
	client: PersonalAgentClient;
	restart(): Promise<void>;
	connect(): Promise<{ handle: string; session: string }>;
	approve(mode: Mode, text?: string): Promise<{ permission: string; query: string; session: string }>;
	connected(mode?: Mode, text?: string): Promise<{ permission: string; session: string }>;
	stateFile(): string | null;
	siblings(): string[];
	cleanup(): Promise<void>;
};

export async function world(options: WorldOptions = {}): Promise<World> {
	const clock = testClock(START, { sleeps: options.sleeps });
	const stub = await startStub({ now: clock.now, companies: ['bento'], decideWithinMs: options.decideWithinMs });
	const dir = mkdtempSync(join(tmpdir(), 'oa-world-'));
	const statePath = join(dir, 'state.json');
	const credentials = recordedCredentials('bento');
	const registration = {
		origin: parseOrigin(stub.origin),
		clientId: credentials.id,
		account: ASK.account,
		asking: { question: ASK.question, purpose: ASK.purpose },
	};
	const pauses = clock.pauses;
	const warnings: string[] = [];
	const agents: Agent[] = [];
	let sessions = 0;

	async function build(): Promise<{ agent: Agent; client: PersonalAgentClient }> {
		const client = createClient({
			...registration,
			clientSecret: credentials.secret,
			lastsSeconds: options.lastsSeconds ?? ASK.lastsSeconds,
			stopWithinSeconds: options.stopWithinSeconds ?? ASK.stopWithinSeconds,
			timeoutMs: options.timeoutMs ?? 400,
			clock,
		});
		const store = await createRecoveryStore({ ...registration, statePath, factsPath: `${statePath}.facts` }, clock);
		const agent = createAgent({
			initial: await store.load(),
			client,
			save: store.save,
			beginRead: store.beginRead,
			clock,
			newSession: () => `session-${(sessions += 1)}`,
			warn: (message) => warnings.push(message),
		});
		await agent.ready();
		agents.push(agent);
		return { agent, client };
	}

	const first = await build();
	const self: World = {
		stub,
		clock,
		statePath,
		pauses,
		warnings,
		agent: first.agent,
		client: first.client,
		async restart() {
			await self.agent.close();
			const next = await build();
			self.agent = next.agent;
			self.client = next.client;
		},
		async connect() {
			const outcome = await self.agent.connect();
			if (outcome.outcome !== 'started') throw new Error(`connect gave ${outcome.outcome}`);
			const handle = stub.handles.at(-1);
			if (handle === undefined) throw new Error('the stub saw no request');
			return { handle, session: outcome.session };
		},
		async approve(mode, text = FIRST_TEXT) {
			const { handle, session } = await self.connect();
			return { ...stub.approve(handle, { mode, text }), session };
		},
		async connected(mode = 'keepCurrent', text = FIRST_TEXT) {
			const { permission, query, session } = await self.approve(mode, text);
			const returned = await self.agent.handleReturn([session], query);
			if (returned.outcome !== 'connected') throw new Error(`return gave ${returned.outcome}`);
			return { permission, session };
		},
		stateFile: () => (existsSync(statePath) ? readFileSync(statePath, 'utf8') : null),
		siblings: () => readdirSync(dir).filter((name) => name !== 'state.json'),
		async cleanup() {
			for (const agent of agents) await agent.close();
			await stub.close();
			rmSync(dir, { recursive: true, force: true });
		},
	};
	return self;
}

export function recordedTokenRequestBody(): unknown {
	return loadExchange('bento-token').request.body;
}
