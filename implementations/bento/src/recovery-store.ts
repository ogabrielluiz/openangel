import { createHash } from 'node:crypto';
import type { Stats } from 'node:fs';
import { mkdir, readFile, realpath } from 'node:fs/promises';
import { basename, dirname, join, sep } from 'node:path';
import type { Clock } from '../../../sdks/typescript/src/core/clock.ts';
import type { Config } from './config.ts';
import type { Permission } from '../../../sdks/typescript/src/core/model.ts';
import { isRecord } from '../../../sdks/typescript/src/core/parse.ts';
import { parseStateFile, serializePermission } from './state-file.ts';
import { discard, diskFile, ownedMetadata } from '../../../sdks/typescript/src/core/store.ts';

const RECOVERY_ERROR = 'cannot recover recipient state; check OA_STATE_PATH and OA_FACTS_PATH for a trusted pair or use a fresh pair';
const SAVE_ERROR = 'cannot persist recipient state; restart with a trusted pair or use a fresh pair';

type Facts = {
	readonly fallback: Permission | null;
	readonly digest: string | null;
};

type RecoveryConfig = Pick<Config, 'origin' | 'clientId' | 'account' | 'asking' | 'statePath' | 'factsPath'>;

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

function sameFile(state: Stats | undefined, facts: Stats | undefined): boolean {
	return state !== undefined && facts !== undefined && state.dev === facts.dev && state.ino === facts.ino;
}

export async function createRecoveryStore(config: RecoveryConfig, clock: Clock): Promise<RecoveryStore> {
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

	function encodeFacts(fallback: Permission | null, digest: string | null): string {
		return JSON.stringify({
			format: 1,
			registration,
			fallback: fallback === null ? null : serializePermission(fallback),
			digest,
		});
	}

	async function markReadUnresolved(): Promise<void> {
		await facts.overwrite(encodeFacts(null, null)).catch(() => facts.discard()).catch(() => undefined);
	}

	async function saveFactsOrDiscardState(fallback: Permission | null, digest: string | null): Promise<void> {
		const record = encodeFacts(fallback, digest);
		try {
			await facts.replace(record);
			await facts.syncDirectory();
		} catch {
			if (digest === null && fallback?.held.kind === 'expired' && !fallback.held.over) {
				await facts.overwrite(record).catch(() => undefined);
			} else {
				await markReadUnresolved();
			}
			await state.discard().catch(() => undefined);
			throw new Error(SAVE_ERROR);
		}
	}

	async function writeState(payload: string | null, activeFallback: Permission | null = null): Promise<void> {
		try {
			if (payload === null) return await state.discard();
			await state.replace(payload);
			await state.syncDirectory();
		} catch {
			if (activeFallback !== null) await saveFactsOrDiscardState(activeFallback, null).catch(() => undefined);
			await state.discard().catch(() => undefined);
			throw new Error(SAVE_ERROR);
		}
	}

	async function save(permission: Permission | null, reading: boolean): Promise<void> {
		const payload = permission === null ? null : serializePermission(permission);
		const fallback: Permission | null = permission?.held.kind === 'active'
			? { ...permission, held: { kind: 'expired', over: false } }
			: permission;
		const digest = permission?.held.kind === 'active' && payload !== null ? sha256(payload) : null;
		if (!reading) await saveFactsOrDiscardState(fallback, digest);
		if (sameFile(await ownedMetadata(statePath).catch(() => undefined), await ownedMetadata(factsPath).catch(() => undefined))) {
			throw new Error(SAVE_ERROR);
		}
		await writeState(payload, !reading && digest !== null ? fallback : null);
	}

	async function load(): Promise<Permission | null> {
		try {
			const stateEntry = await ownedMetadata(statePath);
			const factsEntry = await ownedMetadata(factsPath);
			if (sameFile(stateEntry, factsEntry)) throw new Error(RECOVERY_ERROR);
			const hasState = stateEntry !== undefined;
			const current = factsEntry === undefined ? undefined : decodeFacts(await readFile(factsPath), registration);
			const listings = await Promise.allSettled([state.temporaryPaths(), facts.temporaryPaths()]);
			const incomplete = listings.some((listing) => listing.status === 'rejected');
			const temporaries = listings.flatMap((listing) => listing.status === 'fulfilled' ? listing.value : []);
			if (current === undefined) {
				if (hasState || incomplete || temporaries.length > 0) throw new Error(RECOVERY_ERROR);
				return null;
			}
			const cleanup = await Promise.allSettled(temporaries.map(async (path) => {
				const entry = await ownedMetadata(path);
				if (sameFile(stateEntry, entry) || sameFile(factsEntry, entry)) throw new Error(RECOVERY_ERROR);
				await discard(path);
			}));
			const restored = await recoverState(current, hasState);
			if (incomplete || cleanup.some((result) => result.status === 'rejected')) throw new Error(RECOVERY_ERROR);
			return restored;
		} catch {
			throw new Error(RECOVERY_ERROR);
		}
	}

	async function recoverState({ fallback, digest }: Facts, hasState: boolean): Promise<Permission | null> {
		if (fallback === null) {
			if (hasState) await writeState(null);
			return null;
		}
		const payload = hasState ? await readFile(statePath).catch(() => null) : null;
		if (digest !== null) {
			if (payload !== null && sha256(payload) === digest) {
				const parsed = parseStateFile(payload.toString('utf8'));
				if (
					parsed.ok && parsed.value.held.kind === 'active' && parsed.value.held.useBy > clock.now() &&
					parsed.value.id === fallback.id && parsed.value.received === fallback.received
				) return parsed.value;
			}
			await save(fallback, false);
		} else {
			const expected = serializePermission(fallback);
			if (!payload?.equals(Buffer.from(expected))) await writeState(expected);
		}
		return fallback;
	}
	return { load, save, beginRead: () => saveFactsOrDiscardState(null, null) };
}
