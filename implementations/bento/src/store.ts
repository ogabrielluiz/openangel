import { randomUUID } from 'node:crypto';
import { constants } from 'node:fs';
import type { Stats } from 'node:fs';
import { lstat, mkdir, open, readdir, readFile, rename, unlink } from 'node:fs/promises';
import { basename, dirname, join } from 'node:path';
import type { Permission } from './model.ts';
import { parseStateFile, serializePermission } from './state-file.ts';

export type Store = {
	load(): Promise<Permission | null>;
	/** `null` removes the file: Bento holds no permission. */
	save(permission: Permission | null): Promise<void>;
};

/** What a failed save leaves behind: the facts that must survive, and no text. */
export function withoutText(permission: Permission): Permission {
	return permission.held.kind === 'active' ? { ...permission, held: { kind: 'expired', over: false } } : permission;
}

export function missing(error: unknown): boolean {
	return error instanceof Error && 'code' in error && error.code === 'ENOENT';
}

export async function ownedMetadata(path: string): Promise<Stats | undefined> {
	const entry = await lstat(path).catch((error: unknown) => {
		if (!missing(error)) throw error;
		return undefined;
	});
	if (entry !== undefined && (!entry.isFile() || entry.nlink !== 1)) throw new Error('unowned state file');
	return entry;
}

async function syncDirectory(directory: string): Promise<void> {
	const handle = await open(directory, 'r');
	try {
		await handle.sync();
	} finally {
		await handle.close();
	}
}

// A directory that refuses renames may still allow its file to be emptied in place.
async function overwrite(path: string, content: string): Promise<void> {
	if (await ownedMetadata(path) === undefined) return;
	const file = await open(path, constants.O_WRONLY | constants.O_NOFOLLOW);
	try {
		await file.truncate(0);
		await file.writeFile(content, 'utf8');
		await file.sync();
	} finally {
		await file.close();
	}
}

export async function discard(path: string): Promise<void> {
	if (await ownedMetadata(path) === undefined) return;
	try {
		await unlink(path);
	} catch (error) {
		if (missing(error)) return;
		return overwrite(path, '');
	}
	await syncDirectory(dirname(path));
}

export function diskFile(path: string) {
	const directory = dirname(path);
	const temporaryPrefix = `${basename(path)}.`;
	const temporaryTail = /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}\.tmp$/;
	const ownsTemporary = (candidate: string) => {
		const name = basename(candidate);
		return dirname(candidate) === directory && name.startsWith(temporaryPrefix) && temporaryTail.test(name.slice(temporaryPrefix.length));
	};

	async function temporaryPaths(): Promise<string[]> {
		const entries = await readdir(directory).catch((error: unknown) => {
			if (!missing(error)) throw error;
			return [];
		});
		return entries.map((name) => join(directory, name)).filter(ownsTemporary);
	}

	async function replace(content: string): Promise<void> {
		await ownedMetadata(path);
		const temporary = `${path}.${randomUUID()}.tmp`;
		await mkdir(directory, { recursive: true });
		const file = await open(temporary, 'wx', 0o600);
		try {
			try {
				await file.writeFile(content, 'utf8');
				await file.sync();
			} finally {
				await file.close();
			}
			await rename(temporary, path);
		} catch (error) {
			await discard(temporary).catch(() => undefined);
			throw error;
		}
	}

	async function removeStaleTemporaries(): Promise<void> {
		for (const temporary of await temporaryPaths()) await discard(temporary);
	}
	return {
		discard: () => discard(path),
		overwrite: (content: string) => overwrite(path, content),
		ownsTemporary, removeStaleTemporaries, replace, temporaryPaths,
		syncDirectory: () => syncDirectory(directory),
	};
}

export function createStore(path: string, warn: (message: string) => void): Store {
	const { discard, overwrite, removeStaleTemporaries, replace, syncDirectory } = diskFile(path);

	async function keepFactsOnly(permission: Permission): Promise<void> {
		const facts = serializePermission(withoutText(permission));
		try {
			await replace(facts);
			return;
		} catch {
			// The directory may refuse new files. The old file can still be written in place.
		}
		try {
			await overwrite(facts);
		} catch {
			await discard();
		}
	}

	async function save(permission: Permission | null): Promise<void> {
		if (permission === null) return discard();
		try {
			await replace(serializePermission(permission));
		} catch (error) {
			await keepFactsOnly(permission).catch(() => undefined);
			throw error;
		}
		try {
			await syncDirectory();
		} catch (error) {
			warn(`state saved, but its directory could not be synced: ${error instanceof Error ? error.message : String(error)}`);
		}
	}

	async function load(): Promise<Permission | null> {
		await removeStaleTemporaries();
		let text: string;
		try {
			text = await readFile(path, 'utf8');
		} catch (error) {
			if (missing(error)) return null;
			await discard();
			throw error;
		}
		const parsed = parseStateFile(text);
		if (!parsed.ok) {
			await discard();
			warn(`state file discarded: ${parsed.error}`);
			return null;
		}
		return parsed.value;
	}

	return { load, save };
}
