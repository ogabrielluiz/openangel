// Plays the stories on the TypeScript library, as Player in companies.py does on the one in Python. It runs after NODE from
// public.py, which gives it `library`, `work` and `write`.
const ISSUER = 'http://127.0.0.1:8080', ADDRESS = 'http://127.0.0.1:8081/return', FILE = '/receipt';
const START = Date.UTC(2026, 11, 2, 12);
const cases = [], real = [], early = [], files = new Map();
let story, passed, setBy, queue, flying, round, reads, last, events, decideBy, lasts, angel, recipient;

const now = () => passed + setBy;
const stamp = time => new Date(START + time).toISOString();
const fill = (text, form) => text.replace(/@(-?\d+)/g, (_, more) => form(now() + Number(more)));
const heard = event => events?.push(event);
const say = (kind, said, ...more) => {
	if (!events) return;
	cases.push([kind, decideBy, ...more, ...events].join(' '));
	real.push(said);
};

// ---- What the library finds in the place of its clock, its timers, the connection and its file. What comes later stands in
// the queue.

const settled = () => new Promise(resolve => setImmediate(resolve));

function later(time, run) {
	const one = { at: passed + time, run, unref() {} };
	queue.push(one);
	return one;
}

async function next(end) {
	const due = queue.filter(one => one.at <= end);
	if (!due.length) return false;
	const first = due.reduce((one, other) => (other.at < one.at ? other : one));
	clearTimeout(first);
	passed = Math.max(passed, first.at);
	first.run();
	await settled();
	return true;
}

/** Lets time pass until this work of the library is done. */
async function until(work) {
	let done = false;
	const end = () => { done = true; };
	work.then(end, end);
	await settled();
	while (!done) if (!await next(Infinity)) throw new Error('the library waits for something that never comes');
	return work;
}

Date.now = () => START + now();
globalThis.setTimeout = (run, time) => later(Math.max(1, time), () => { heard(`clock ${now()}`); run(); });
globalThis.clearTimeout = one => { queue = queue.filter(other => other !== one); };
AbortSignal.timeout = () => new AbortController().signal;

globalThis.disk = {
	lstat: async path => {
		if (!files.has(path)) throw Object.assign(new Error('no such file'), { code: 'ENOENT' });
		return { isFile: () => true, nlink: 1, size: files.get(path).length };
	},
	mkdir: async () => {},
	open: async path => ({ writeFile: async text => { files.set(path, text); }, sync: async () => {}, close: async () => {} }),
	readdir: async () => [],
	readFile: async path => files.get(path),
	rename: async (from, to) => {
		files.set(to, files.get(from));
		files.delete(from);
		last = JSON.parse(files.get(to)).permission ?? last;
	},
	unlink: async path => { files.delete(path); },
};
const DISK = `data:text/javascript,export const { ${Object.keys(disk)} } = globalThis.disk`;
registerHooks({
	resolve: (name, context, next) =>
		(name === 'node:fs/promises' ? { url: DISK, shortCircuit: true } : next(name, context)),
});

const answer = (status, body) => ({
	status, body: { cancel: async () => {}, async *[Symbol.asyncIterator]() { yield Buffer.from(body); } },
});

globalThis.fetch = (url, { method }) => new Promise((resolve, reject) => {
	const path = url.slice(ISSUER.length);
	if (method === 'POST' && path === '/openangel/permissions') {
		round += 1;
		[events, decideBy] = [null, now() + lasts];
		resolve(answer(201, JSON.stringify({ request: `r${round}`, decideBy: stamp(decideBy) })));
		return;
	}
	let took, status, body, said;
	if (path === '/openangel/token') {
		let seconds;
		[took, status, seconds] = story.tokens.shift() ?? [0, 200, 3600];
		body = JSON.stringify({ access_token: 't', token_type: 'Bearer', expires_in: seconds });
	} else {
		if (!events) early.push(path);
		reads += 1;
		const read = path.replace(`/openangel/permissions/p${round}?request=r${round}`, 'request')
			.replace(new RegExp(`^/openangel/permissions/p${round}\\?received=(\\d+)$`), 'received $1');
		say('asks', read, now());
		[took, status, body, said] = story.replies.shift() ?? [100, 503, '', 'unusable'];
	}
	const ours = events;			// the reply can come when the company is already connecting anew
	flying += 1;
	later(took, () => {
		flying -= 1;
		ours?.push(said ? `read ${fill(said, String)} ${now()}` : `clock ${now()}`);
		if (status) resolve(answer(status, fill(body, stamp)));
		else reject(new TypeError('no connection'));
	});
});

// ---- What the story does

async function open() {
	const asks = { account: 'Ana', question: 'Which food do you like?', purpose: 'To suggest a menu', factsPath: FILE };
	recipient = await until(angel.recipient(angel.credentials('menu', 'secret'), asks));
}

const acts = {
	async wait(time) {
		const end = passed + time;
		while (await next(end));
		passed = end;
	},
	async connect(time, back) {
		lasts = time;
		heard(`clock ${now()}`);
		try {
			await until(recipient.start('browser'));
		} catch (error) {
			if (error instanceof OpenAngelError) return;	// it is connected or trying, it got no token, or time is up already
			throw error;
		}
		await acts.wait(back);
		events = [`clock ${now()}`];
		await until(recipient.finish('browser', `${ADDRESS}?iss=${ISSUER}&request=r${round}&permission=p${round}`));
	},
	async sync() {
		heard(`clock ${now()}`);
		const before = reads;
		if (await until(recipient.sync()) !== 'unreachable' && reads === before) say('asks', 'none', now());
	},
	async look() {
		heard(`clock ${now()}`);
		const it = await until(recipient.current());
		const ours = last?.id === `p${round}`;
		if (it.attempt === 'open') say('connecting', 'trying');
		// It can still show an older permission that is over.
		else if (it.state === 'none' || !ours) say('connecting', 'unconnected');
		else if (it.state === 'active') {
			const text = Buffer.from(it.paragraph).toString('hex');
			say('connecting', `holds x${text} ${it.version} ${Date.parse(it.useBy) - START} received ${last.received}`);
		} else {
			const has = it.state === 'cleared' ? 'cleared' : it.connected ? 'ranOut' : 'over';
			say('connecting', `${has} received ${last.received}`);
		}
	},
	async set(by) {
		while (flying) await next(Infinity);
		setBy += by;
	},
	async restart() {
		heard(flying || last?.id !== `p${round}` ? 'abandoned' : 'lost');
		[queue, flying] = [[], 0];
		await open();
	},
	async crash(after) {
		heard(`clock ${now()}`);
		recipient.sync();
		await settled();
		await acts.wait(after);
		await acts.restart();
	},
};

const { OpenAngel, OpenAngelError } = await import(library + 'index.ts');
angel = new OpenAngel(ISSUER, ADDRESS);
for (const line of readFileSync(work + '/stories', 'utf8').split('\n').slice(0, -1)) {
	story = JSON.parse(line);
	[passed, setBy, queue, flying, round, reads, last, events] = [100_000, 0, [], 0, 0, 0, null, null];
	files.clear();
	await open();
	for (const [act, ...numbers] of story.acts) await acts[act](...numbers);
}
if (early.length) throw new Error(`it reads ${early[0]} before the browser is back`);
write('cases-typescript', cases);
write('real-typescript', real);
