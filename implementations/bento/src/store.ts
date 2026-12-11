import { randomUUID } from 'node:crypto';
import { constants } from 'node:fs';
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

export function diskFile(path: string) {
	const directory = dirname(path);
	const temporaryPrefix = `${basename(path)}.`;
	const temporaryTail = /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}\.tmp$/;
	const ownsTemporary = (candidate: string) => {
		const name = basename(candidate);
		return dirname(candidate) === directory && name.startsWith(temporaryPrefix) && temporaryTail.test(name.slice(temporaryPrefix.length));
	};

	async function syncDirectory(): Promise<void> {
		const handle = await open(directory, 'r');
		try {
			await handle.sync();
		} finally {
			await handle.close();
		}
	}

	async function discard(): Promise<void> {
		try {
			await unlink(path);
		} catch (error) {
			if (missing(error)) return;
			return overwrite('');
		}
		await syncDirectory();
	}

	async function removeStaleTemporaries(): Promise<void> {
		let entries;
		try {
			entries = await readdir(directory, { withFileTypes: true });
		} catch (error) {
			if (missing(error)) return;
			throw error;
		}
		let removed = false;
		for (const entry of entries) {
			const candidate = join(directory, entry.name);
			if (!entry.isFile() || !ownsTemporary(candidate)) continue;
			await unlink(candidate);
			removed = true;
		}
		if (removed) await syncDirectory();
	}

	async function replace(content: string): Promise<void> {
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
			await unlink(temporary).catch(() => undefined);
			throw error;
		}
	}

	// A directory that refuses renames may still allow its file to be emptied in place.
	async function overwrite(content: string): Promise<void> {
		const entry = await lstat(path);
		if (!entry.isFile() || entry.nlink !== 1) throw new Error('cannot overwrite an unowned state file');
		const file = await open(path, constants.O_RDWR | constants.O_NOFOLLOW);
		try {
			await file.truncate(0);
			await file.writeFile(content, 'utf8');
			await file.sync();
		} finally {
			await file.close();
		}
	}
	return { discard, overwrite, ownsTemporary, removeStaleTemporaries, replace, syncDirectory };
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
