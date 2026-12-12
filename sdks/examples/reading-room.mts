import { randomBytes } from 'node:crypto';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { join } from 'node:path';
import { OpenAngel, type Credentials, type Recipient } from '@openangel/sdk';

const [issuer, directory, port] = process.argv.slice(2);
if (!issuer || !directory) throw new Error('Supply the agent origin and a private demo directory.');
const template = readFileSync(new URL('reading-room.html', import.meta.url), 'utf8');
const css = readFileSync(new URL('room.css', import.meta.url));
const { account, question, purpose, stories } = JSON.parse(readFileSync(new URL('stories.json', import.meta.url), 'utf8'));
const clientPath = join(directory, 'client.json');
const factsPath = join(directory, 'facts.json');
const session = randomBytes(24).toString('base64url');
let signedIn = false;
let recipient: Recipient | undefined;

async function page(): Promise<string> {
	const current = await recipient?.current();
	const state = current?.attempt === 'open' ? 'pending' : current?.state ?? 'none';
	const answer = current?.paragraph ?? '';
	const [, headline, description] = stories.find(([word]: string[]) => answer.toLowerCase().includes(word));
	const connected = current?.connected || state === 'pending';
	const heading = {
		none: 'Choose stories with OpenAngel', pending: 'Waiting for your decision', active: 'Your shared answer',
		expired: 'Your answer has expired', cleared: 'Your answer was removed', revoked: 'Sharing has stopped',
	}[state];
	const detail = answer || (connected ? 'Reading Room has no answer to use right now.'
		: 'Share a short answer about your interests. You choose what we receive and how long we can use it.');
	const fields: Record<string, string> = { state, headline, description, heading, detail,
		action: connected ? 'refresh' : 'connect', button: connected ? 'Check for updates' : 'Connect with OpenAngel' };
	return template.replace(/\{\{(\w+)\}\}/g, (_, key) =>
		fields[key].replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;'));
}

function open(credentials: Credentials): Promise<Recipient> {
	return app.recipient(credentials, { account, question, purpose, factsPath });
}

async function onReturn(url: string): Promise<string> {
	if (recipient) {
		await recipient.finish(session, url);
		return '/';
	}
	const credentials = await app.finishRegistration(session, url);
	if (!credentials) return '/';
	const { issuer, returnAddress, clientId, clientSecret } = credentials;
	writeFileSync(clientPath, JSON.stringify({ issuer, returnAddress, clientId, clientSecret }), { flag: 'wx', mode: 0o600 });
	recipient = await open(credentials);
	return recipient.start(session);
}

const server = createServer(async (req, res) => {
	res.setHeader('Cache-Control', 'no-store');
	res.setHeader('Referrer-Policy', req.url === '/' ? 'same-origin' : 'no-referrer');
	res.setHeader('Content-Security-Policy', "default-src 'none'; style-src 'self'; frame-ancestors 'none'; base-uri 'none'");
	res.setHeader('X-Content-Type-Options', 'nosniff');
	const fail = (status: number) => res.writeHead(status, { 'Content-Type': 'text/plain' }).end('Could not complete this step. Return to Reading Room.');
	const go = (location: string) => res.writeHead(303, { Location: location }).end();
	const { method, url, headers } = req;
	if (!ready || headers.host !== host || !url) return fail(403);
	if (method === 'GET' && url === '/room.css') return res.writeHead(200, { 'Content-Type': 'text/css' }).end(css);
	const cookies = headers.cookie?.split(';').map(s => s.trim()).filter(s => s.startsWith('oa_reader='));
	if (!signedIn && method === 'GET' && url === '/') {
		signedIn = true;
		res.setHeader('Set-Cookie', 'oa_reader=' + session + '; HttpOnly; SameSite=Lax; Path=/');
	} else if (!signedIn || cookies?.length !== 1 || cookies[0] !== 'oa_reader=' + session) {
		return fail(403);
	}
	try {
		if (method === 'GET' && url === '/') {
			const body = await page();
			return res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' }).end(body);
		}
		if (method === 'GET' && url.startsWith('/return?')) return go(await onReturn(origin + url));
		if (method !== 'POST' || headers.origin !== origin) return fail(403);
		if (url === '/connect') return go(await (recipient ? recipient.start(session) : app.startRegistration(session)));
		if (url === '/refresh' && recipient) {
			await recipient.sync();
			return go('/');
		}
		return fail(404);
	} catch {
		return fail(400);
	}
});

let ready = false;
await new Promise<void>(resolve => { server.listen(Number(port ?? 0), '::1', resolve); });
const address = server.address();
if (!address || typeof address === 'string') throw new Error('Expected a loopback address.');
const host = '[::1]:' + address.port;
const origin = 'http://' + host;
const app = new OpenAngel(issuer, origin + '/return');
if (existsSync(clientPath)) {
	const saved = JSON.parse(readFileSync(clientPath, 'utf8'));
	if (saved.issuer !== issuer || saved.returnAddress !== app.returnAddress) throw new Error('Use the original issuer and callback.');
	recipient = await open(app.credentials(saved.clientId, saved.clientSecret));
}
ready = true;
console.log(origin);
