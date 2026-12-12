import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { isRecord } from '../../../sdks/typescript/src/core/parse.ts';

export type Exchange = {
	readonly id: string;
	readonly request: {
		readonly method: string;
		readonly path: string;
		readonly headers: Record<string, string>;
		readonly body: unknown;
	};
	readonly response: {
		readonly status: number;
		readonly headers: Record<string, string>;
		readonly body: unknown;
	};
};

export const WIRE_DIR = join(import.meta.dirname, '..', '..', '..', 'examples', 'lunch-paragraph', 'wire');

function isStringRecord(value: unknown): value is Record<string, string> {
	return isRecord(value) && Object.values(value).every((entry) => typeof entry === 'string');
}

function isExchange(value: unknown): value is Exchange {
	if (!isRecord(value) || typeof value['id'] !== 'string') return false;
	const { request, response } = value;
	return (
		isRecord(request) &&
		typeof request['method'] === 'string' &&
		typeof request['path'] === 'string' &&
		isStringRecord(request['headers']) &&
		isRecord(response) &&
		typeof response['status'] === 'number' &&
		isStringRecord(response['headers'])
	);
}

export function loadExchange(id: string): Exchange {
	const raw: unknown = JSON.parse(readFileSync(join(WIRE_DIR, `${id}.json`), 'utf8'));
	if (!isExchange(raw)) throw new Error(`recorded exchange ${id} has an unexpected shape`);
	return raw;
}

export function recordedCredentials(actor: string): { id: string; secret: string } {
	const header = loadExchange(`${actor}-token`).request.headers['authorization'];
	const encoded = header?.split(' ')[1];
	if (encoded === undefined) throw new Error('recorded token request lacks Basic credentials');
	const [id, secret] = Buffer.from(encoded, 'base64').toString('utf8').split(':');
	if (id === undefined || secret === undefined) throw new Error('recorded Basic credentials are invalid');
	return { id, secret };
}

function field(body: unknown, name: string): string {
	const value = isRecord(body) ? body[name] : undefined;
	if (typeof value !== 'string') throw new Error(`recorded body lacks ${name}`);
	return value;
}

export function recordedToken(actor: string): string {
	return field(loadExchange(`${actor}-token`).response.body, 'access_token');
}

export function recordedHandle(exchange: string): string {
	return field(loadExchange(exchange).response.body, 'request');
}

export function recordedPermissionId(exchange: string): string {
	const id = loadExchange(exchange).request.path.split('?')[0]?.split('/').at(-1);
	if (id === undefined) throw new Error(`recorded path of ${exchange} has no permission id`);
	return id;
}

export function recordedAsk(exchange: string): { question: string; purpose: string; account: string; lastsSeconds: number; stopWithinSeconds: number } {
	const body = loadExchange(exchange).request.body;
	if (!isRecord(body)) throw new Error(`recorded request ${exchange} has no body`);
	const { lastsSeconds, stopWithinSeconds } = body;
	if (typeof lastsSeconds !== 'number' || typeof stopWithinSeconds !== 'number') throw new Error('recorded periods are invalid');
	return {
		question: field(body, 'question'),
		purpose: field(body, 'purpose'),
		account: field(body, 'account'),
		lastsSeconds,
		stopWithinSeconds,
	};
}

export function recordedText(exchange: string): string {
	const body = loadExchange(exchange).response.body;
	const answer = isRecord(body) ? body['answer'] : undefined;
	return field(answer, 'text');
}

export function recordedBody(exchange: string): Record<string, unknown> {
	const body = loadExchange(exchange).response.body;
	if (!isRecord(body)) throw new Error(`recorded response ${exchange} has no object body`);
	return { ...body };
}

export function withAnswer(base: Record<string, unknown>, patch: Record<string, unknown>): Record<string, unknown> {
	const answer = base['answer'];
	return { ...base, answer: isRecord(answer) ? { ...answer, ...patch } : patch };
}
