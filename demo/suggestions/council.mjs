import { randomUUID } from 'node:crypto';
import { createInterface } from 'node:readline';
import { OpenAngel } from '../../sdks/typescript/dist/index.js';

const topics = [
	{ phrase: 'Quero um banco na sombra.', kind: 'vote', id: '17' },
	{ phrase: 'Quero um banco na sombra.', kind: 'idea', id: 'shaded-seating' },
	{ phrase: 'Quero um bebedouro.', kind: 'idea', id: 'drinking-water' },
	{ phrase: 'Quero uma ciclovia.', kind: 'vote', id: '23' },
];

function label(topic) {
	return topic.kind + ':' + topic.id;
}

function view({ state, version, paragraph, useBy }) {
	const topic = topics.find(item => item.kind === 'idea' && item.phrase === paragraph);
	const results = topic ? [label(topic)] : [];
	return { state, version, paragraph, useBy, catalog: topics.map(label), results };
}

function reply(value) {
	console.log(JSON.stringify(value));
}

const lines = createInterface({ input: process.stdin })[Symbol.asyncIterator]();
const config = JSON.parse((await lines.next()).value);
const app = new OpenAngel(config.issuer, config.address);
const session = randomUUID();
const reader = await app.recipient(app.credentials(config.client, config.secret), {
	account: config.account, question: config.question, purpose: config.purpose,
	factsPath: 'receipt.json', stopWithinSeconds: config.stop, autoRefresh: false,
});
try {
	reply('ready');
	for await (const line of lines) {
		const request = JSON.parse(line);
		switch (request.op) {
			case 'start': reply(await reader.start(session)); break;
			case 'finish': reply(await reader.finish(session, request.callback)); break;
			case 'sync': reply(await reader.sync()); break;
			case 'view': reply(view(await reader.current())); break;
			default: throw new Error('Unknown test operation');
		}
	}
} finally {
	await reader.close();
}
