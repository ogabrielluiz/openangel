import { randomBytes } from 'node:crypto';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:https';
import { join } from 'node:path';
import { OpenAngel, type Credentials, type Recipient } from '@openangel/sdk';
import { pickDish } from './pick.ts';

function config() {
    const [issuer, root, keys, port, window] = process.argv.slice(2);
    if (!issuer || !root || !keys || !port || !window || process.argv.length !== 7) {
        throw new Error('Expected issuer, data directory, certificate directory, port and use window.');
    }
    return { issuer, root, keys, port: Number(port), period: Number(window) };
}

const { issuer, root, keys, port, period } = config();
const bytes = (name: string) => readFileSync(join(keys, name));
const clientPath = join(root, 'state', 'client.json');
const access = readFileSync(join(root, 'access'), 'utf8').trim();
const session = randomBytes(32).toString('hex');
const cookie = '__Host-oa_meal=' + session;
const account = 'cook@example.test';
const question = 'What do you like for a quick weekday lunch?';
const recipes = [
    { name: 'Basil tomato pasta', what: 'Linguine, tomatoes, fresh basil', minutes: 22, words: ['pasta'] },
    { name: 'Crispy tofu bowl', what: 'Sesame, cucumber, steamed rice', minutes: 15, words: ['tofu'] },
    { name: 'Braised lentil bowl', what: 'Roasted carrots and parsley', minutes: 45, words: ['lentil'] },
    { name: 'Spinach hummus wrap', what: 'Pickled carrots, sesame, greens', minutes: 18, words: ['wrap'] },
    { name: 'Coconut chickpea curry', what: 'Ginger, lime, basmati rice', minutes: 16, words: ['curry'] },
    { name: 'Mushroom risotto', what: 'Arborio rice, thyme, parmesan', minutes: 20, words: ['risotto'] },
].map(item => ({ ...item, price: '' }));
const assets = new Map(['/style.css', '/app.js'].map(name => [name, readFileSync('.' + name)]));
const html = readFileSync('page.html', 'utf8').replaceAll('PRODUCT', 'Lunch Club').replace('THEME', 'meal');
let recipient: Recipient | undefined;
let signedIn = false;
let ready = false;

function open(creds: Credentials) {
    return app.recipient(creds, {
        account, question, purpose: 'Plan three weekday lunches from our recipe collection',
        factsPath: join(root, 'facts', 'receipt.json'), lastsSeconds: 3600, stopWithinSeconds: period,
    });
}

async function view() {
    const snap = await recipient?.current();
    const text = snap?.paragraph ?? null;
    const short = text?.includes('twenty minutes');
    const menu = recipes.filter(dish => !short || dish.minutes <= 20);
    const rows = ['Mon', 'Tue', 'Wed'].map(day => {
        const { dish } = pickDish(menu, 0, text);
        const index = menu.findIndex(row => row === dish);
        const item = menu[index];
        if (!item) throw new Error('Meal selection requires three recipes.');
        menu.splice(index, 1);
        return [day, item.name, item.what, item.minutes + ' min'];
    });
    return { state: snap?.state ?? 'none', version: snap?.version, until: snap?.useBy,
        connected: snap?.connected ?? false, waiting: snap?.attempt === 'open',
        title: short ? 'Lunch in 20 minutes' : 'This week’s lunches', rows };
}

async function callback(url: string) {
    if (recipient) {
        await recipient.finish(session, url);
        return '/';
    }
    const credentials = await app.finishRegistration(session, url);
    if (!credentials) return '/';
    const { issuer, returnAddress, clientId, clientSecret } = credentials;
    writeFileSync(clientPath, JSON.stringify({ issuer, returnAddress, clientId, clientSecret }), { mode: 0o600, flag: 'wx' });
    recipient = await open(credentials);
    return recipient.start(session);
}

const server = createServer({ key: bytes('meal.key'), cert: bytes('meal.pem') }, async (req, res) => {
    res.setHeader('Cache-Control', 'no-store');
    res.setHeader('Referrer-Policy', req.url === '/' ? 'same-origin' : 'no-referrer');
    res.setHeader('Content-Security-Policy',
        "default-src 'self'; frame-ancestors 'none'; base-uri 'none'; object-src 'none'");
    res.setHeader('X-Content-Type-Options', 'nosniff');
    const fail = (status: number) => res.writeHead(status).end();
    const go = (location: string) => res.writeHead(303, { Location: location }).end();
    const { method, url, headers } = req;
    if (!ready || !url || headers.host !== host || req.headersDistinct.host?.length !== 1) return fail(403);
    const cookies = headers.cookie?.split(';').map(s => s.trim()).filter(s => s.startsWith('__Host-oa_meal='));
    const authenticated = signedIn && cookies?.length === 1 && cookies[0] === cookie;
    try {
        if (method === 'GET' && url === '/') {
            return res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' }).end(html);
        }
        if (method === 'GET' && assets.has(url)) {
            return res.writeHead(200, { 'Content-Type': url === '/app.js' ? 'text/javascript' : 'text/css' }).end(assets.get(url));
        }
        if (method === 'POST' && (headers.origin !== origin || req.headersDistinct.origin?.length !== 1)) return fail(403);
        if (method === 'POST' && url === '/login' && !signedIn && access && headers['x-lab-code'] === access) {
            signedIn = true;
            res.setHeader('Set-Cookie', cookie + '; Path=/; Secure; HttpOnly; SameSite=Lax');
            return go('/');
        }
        if (!authenticated) return fail(403);
        if (method === 'GET' && url === '/view') {
            return res.writeHead(200, { 'Content-Type': 'application/json' }).end(JSON.stringify(await view()));
        }
        if (method === 'GET' && url.startsWith('/return?')) return go(await callback(origin + url));
        if (method === 'POST' && url === '/connect') {
            return go(await (recipient ? recipient.start(session) : app.startRegistration(session)));
        }
        if (method === 'POST' && url === '/refresh' && recipient) {
            await recipient.sync();
            return go('/');
        }
        return fail(404);
    } catch {
        return fail(400);
    }
});

await new Promise<void>(resolve => server.listen(port, '127.0.0.1', resolve));
const bound = server.address();
if (!bound || typeof bound === 'string') throw new Error('No address');
const host = '127.0.0.1:' + bound.port;
const origin = 'https://' + host;
const app = new OpenAngel(issuer, origin + '/return');
if (existsSync(clientPath)) {
    const saved = JSON.parse(readFileSync(clientPath, 'utf8'));
    if (saved.issuer !== issuer || saved.returnAddress !== app.returnAddress) throw new Error('Mismatched app binding');
    recipient = await open(app.credentials(saved.clientId, saved.clientSecret));
}
ready = true;
console.log(origin);
