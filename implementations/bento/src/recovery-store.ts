import { createHash } from 'node:crypto';
import type { Stats } from 'node:fs';
import { lstat, mkdir, readFile, realpath } from 'node:fs/promises';
import { basename, dirname, join, sep } from 'node:path';
import type { Clock } from './clock.ts';
import type { Config } from './config.ts';
import type { Permission } from './model.ts';
import { isRecord } from './parse.ts';
import { parseStateFile, serializePermission } from './state-file.ts';
import { diskFile, missing, withoutText } from './store.ts';

const RECOVERY_ERROR = 'cannot recover recipient state; check OA_STATE_PATH and OA_FACTS_PATH for a trusted pair or use a fresh pair';
const SAVE_ERROR = 'cannot persist recipient state; restart with a trusted pair or use a fresh pair';

type Facts = {
	readonly fallback: Permission | null;
	readonly digest: string | null;
};

type RecoveryStore = {
	load(): Promise<Permission | null>;
	beginRead(): Promise<void>;
	save(permission: Permission | null, reading: boolean): Promise<void>;
};

function sha256(content: string | Buffer): string {
	return createHash('sha256').update(content).digest('hex');
}

function decodeFacts(bytes: Buffer, registration: string): Facts {
	const raw: unknown = JSON.parse(bytes.toString('utf8'));
	if (!isRecord(raw) || Object.keys(raw).length !== 4 || raw['format'] !== 1 || raw['registration'] !== registration) {
		throw new Error(RECOVERY_ERROR);
	}
	const { fallback, digest } = raw;
	if (fallback === null && digest === null) return { fallback: null, digest: null };
	const parsed = parseStateFile(fallback);
	if (!parsed.ok || parsed.value.held.kind === 'active' || serializePermission(parsed.value) !== fallback) {
		throw new Error(RECOVERY_ERROR);
	}
	if (digest === null) return { fallback: parsed.value, digest: null };
	const { held } = parsed.value;
	if (typeof digest !== 'string' || !/^[0-9a-f]{64}$/.test(digest) || held.kind !== 'expired' || held.over) {
		throw new Error(RECOVERY_ERROR);
	}
	return { fallback: parsed.value, digest };
}

async function canonicalFile(path: string): Promise<string> {
	const parent = dirname(path);
	await mkdir(parent, { recursive: true });
	return join(await realpath(parent), basename(path));
}

async function metadata(path: string): Promise<Stats | undefined> {
	const entry = await lstat(path).catch((error: unknown) => {
		if (!missing(error)) throw error;
		return undefined;
	});
	if (entry !== undefined && (!entry.isFile() || entry.nlink !== 1)) throw new Error(RECOVERY_ERROR);
	return entry;
}

function sameFile(state: Stats | undefined, facts: Stats | undefined): boolean {
	return state !== undefined && facts !== undefined && state.dev === facts.dev && state.ino === facts.ino;
}

export async function createRecoveryStore(config: Config, clock: Clock): Promise<RecoveryStore> {
	const { question, purpose } = config.asking;
	const registration = sha256(JSON.stringify([config.origin.given, config.clientId, config.account, question, purpose]));
	const [statePath, factsPath] = await Promise.all([canonicalFile(config.statePath), canonicalFile(config.factsPath)]).catch(() => {
		throw new Error(RECOVERY_ERROR);
	});
	const state = diskFile(statePath);
	const facts = diskFile(factsPath);
	const stateName = statePath.normalize().toLowerCase();
	const factsName = factsPath.normalize().toLowerCase();
	if (
		stateName === factsName || stateName.startsWith(`${factsName}${sep}`) || factsName.startsWith(`${stateName}${sep}`) ||
		state.ownsTemporary(factsPath) || facts.ownsTemporary(statePath)
	) {
		throw new Error(RECOVERY_ERROR);
	}

	async function writeFacts(fallback: Permission | null, digest: string | null): Promise<void> {
		await facts.replace(JSON.stringify({
			format: 1,
			registration,
			fallback: fallback === null ? null : serializePermission(fallback),
			digest,
		}));
		await facts.syncDirectory();
	}

	async function writeState(payload: string | null): Promise<void> {
		if (payload === null) return state.discard();
		await state.replace(payload);
		await state.syncDirectory();
	}

	async function invalidateFacts(): Promise<void> {
		await facts.overwrite('').catch(() => facts.discard()).catch(() => undefined);
	}

	async function saveFacts(fallback: Permission | null, digest: string | null): Promise<void> {
		try {
			await writeFacts(fallback, digest);
		} catch {
			// An old active digest must no longer authorize a restored copy.
			await invalidateFacts();
			await state.discard().catch(() => undefined);
			throw new Error(SAVE_ERROR);
		}
	}

	async function save(permission: Permission | null, reading: boolean): Promise<void> {
		const payload = permission === null ? null : serializePermission(permission);
		const fallback = permission === null ? null : withoutText(permission);
		const digest = permission?.held.kind === 'active' && payload !== null ? sha256(payload) : null;
		if (!reading) await saveFacts(fallback, digest);
		if (sameFile(await metadata(statePath).catch(() => undefined), await metadata(factsPath).catch(() => undefined))) {
			await invalidateFacts();
			throw new Error(SAVE_ERROR);
		}
		try {
			await writeState(payload);
		} catch {
			if (!reading && digest !== null) {
				await writeFacts(fallback, null).catch(invalidateFacts);
			}
			const redacted = fallback === null ? '' : serializePermission(fallback);
			await state.overwrite(redacted).catch(() => state.discard().catch(() => undefined));
			throw new Error(SAVE_ERROR);
		}
	}

	async function load(): Promise<Permission | null> {
		try {
			const stateEntry = await metadata(statePath);
			const factsEntry = await metadata(factsPath);
			if (sameFile(stateEntry, factsEntry)) throw new Error(RECOVERY_ERROR);
			const hasState = stateEntry !== undefined;
			const current = factsEntry === undefined ? undefined : decodeFacts(await readFile(factsPath), registration);
			if (current === undefined && hasState) throw new Error(RECOVERY_ERROR);
			await state.removeStaleTemporaries();
			await facts.removeStaleTemporaries();
			if (current === undefined) return null;

			const payload = hasState ? await readFile(statePath).catch(() => null) : null;
			const { fallback, digest } = current;
			if (digest !== null) {
				if (payload !== null && sha256(payload) === digest) {
					const parsed = parseStateFile(payload.toString('utf8'));
					if (
						parsed.ok && parsed.value.held.kind === 'active' && parsed.value.held.useBy > clock.now() &&
						parsed.value.id === fallback?.id && parsed.value.received === fallback.received
					) return parsed.value;
				}
				await save(fallback, false);
			} else {
				const expected = fallback === null ? null : serializePermission(fallback);
				if (expected === null ? hasState : !payload?.equals(Buffer.from(expected))) await writeState(expected);
			}
			return fallback;
		} catch {
			throw new Error(RECOVERY_ERROR);
		}
	}
	return { load, save, beginRead: () => saveFacts(null, null) };
}
