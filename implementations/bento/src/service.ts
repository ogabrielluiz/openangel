import { readFileSync } from 'node:fs';
import type { Server } from 'node:http';
import { join } from 'node:path';
import { createAgent } from '../../../sdks/typescript/src/core/agent.ts';
import type { Agent } from '../../../sdks/typescript/src/core/agent.ts';
import { appSurface } from './app.ts';
import { createClient } from '../../../sdks/typescript/src/core/client.ts';
import type { Clock } from '../../../sdks/typescript/src/core/clock.ts';
import type { Config } from './config.ts';
import type { Site } from './pages.ts';
import { startScheduler } from '../../../sdks/typescript/src/core/scheduler.ts';
import { createHttpServer, listen } from './server.ts';
import { newSession } from './session.ts';
import { createRecoveryStore } from './recovery-store.ts';
import { testInterface } from './test-interface.ts';

const REQUEST_TIMEOUT_MS = 3000;
const STYLESHEET = join(import.meta.dirname, '..', 'assets', 'bento.css');

export type Service = {
	readonly agent: Agent;
	readonly server: Server;
	readonly port: number;
	/**
	 * For tests, which move a test clock and then wait for what that started: nothing in the service calls it.
	 * Resolves once nothing the service started on its own is under way: a scheduled read, a plan, a save.
	 * A save is waited for by asking the agent for a view, which ends after the saves started before it. The view is
	 * thrown away: it is asked for only to wait.
	 */
	idle(): Promise<void>;
	stop(): Promise<void>;
};

export type ServiceOptions = {
	readonly config: Config;
	readonly clock: Clock;
	readonly log: (message: string) => void;
};

export async function startService(options: ServiceOptions): Promise<Service> {
	const { config, clock, log } = options;
	const shutdown = new AbortController();
	const store = await createRecoveryStore(config, clock);
	const agent = createAgent({
		initial: await store.load(),
		client: createClient({ ...config, timeoutMs: REQUEST_TIMEOUT_MS, clock, shutdown: shutdown.signal }),
		save: store.save,
		beginRead: store.beginRead,
		clock,
		newSession,
		warn: log,
	});
	await agent.ready();
	const site: Site = {
		account: config.account,
		...config.asking,
		agentUrl: config.origin.kind === 'allowed' ? config.origin.url : null,
	};
	const stylesheet = readFileSync(STYLESHEET, 'utf8');
	const customerFacing = appSurface({ agent, site, stylesheet });
	const server = createHttpServer({ surfaces: [testInterface(agent)], unmatched: customerFacing, hostName: config.listenName, log });
	const port = await listen(server, config.listenHost, config.listenPort);
	const scheduler = config.scheduler
		? startScheduler({ agent, clock, pauseMs: config.pauseSeconds * 1000, stopWithinMs: config.stopWithinSeconds * 1000, warn: log })
		: undefined;
	return {
		agent,
		server,
		port,
		async idle() {
			await scheduler?.idle();
			await agent.view();
		},
		async stop() {
			scheduler?.stop();
			shutdown.abort();
			server.close();
			server.closeAllConnections();
			await agent.close();
		},
	};
}
