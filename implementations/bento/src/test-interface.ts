import type { Agent } from '../../../sdks/typescript/src/core/agent.ts';
import type { ConnectOutcome, ReturnOutcome, SyncOutcome } from '../../../sdks/typescript/src/core/model.ts';
import { json } from './server.ts';
import type { Errors, Route, Surface } from './server.ts';
import { sessionCookie, sessionsIn } from './session.ts';

function connectReply(outcome: ConnectOutcome) {
	if (outcome.outcome === 'started') {
		return json(200, { outcome: 'started', goTo: outcome.goTo }, { 'set-cookie': sessionCookie(outcome.session) });
	}
	return json(200, { outcome: outcome.outcome });
}

/** What the check has always been told when a call goes wrong. */
export const JSON_ERRORS: Errors = {
	notFound: () => json(404, { error: 'not found' }),
	notAllowed: (allow) => json(405, { error: 'method not allowed' }, { allow }),
	failed: () => json(500, { error: 'internal error' }),
	fromElsewhere: () => json(403, { error: 'forbidden' }),
	wrongAddress: () => json(421, { error: 'wrong address' }),
};

const plain = (outcome: SyncOutcome | ReturnOutcome) => json(200, { outcome: outcome.outcome });

/** The four routes the recipient check drives. They call the same acts as the app. */
export function testInterface(agent: Agent): Surface {
	return { routes: testInterfaceRoutes(agent), errors: JSON_ERRORS };
}

function testInterfaceRoutes(agent: Agent): readonly Route[] {
	return [
		{ method: 'GET', path: '/personalization', run: async () => json(200, { ...(await agent.personalization()) }) },
		{ method: 'POST', path: '/connect', run: async () => connectReply(await agent.connect()) },
		{
			method: 'GET',
			path: '/return',
			run: async (request) => plain(await agent.handleReturn(sessionsIn(request.headers.cookie), request.query)),
		},
		{ method: 'POST', path: '/sync', run: async () => plain(await agent.sync()) },
	];
}
