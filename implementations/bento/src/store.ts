import { randomUUID } from 'node:crypto';
import { mkdir, open, readdir, readFile, rename, unlink } from 'node:fs/promises';
import { basename, dirname, join } from 'node:path';
import type { Permission } from './model.ts';
import { parseStateFile, serializePermission } from './state-file.ts';

export type Store = {
	load(): Promise<Permission | null>;
	/** `null` removes the file: Bento holds no permission. */
	save(permission: Permission | null): Promise<void>;
};

/** What a failed save leaves behind: the facts that must survive, and no text. */
function withoutText(permission: Permission): Permission {
	return permission.held.kind === 'active' ? { ...permission, held: { kind: 'expired', over: false } } : permission;
}

function missing(error: unknown): boolean {
	return error instanceof Error && 'code' in error && error.code === 'ENOENT';
}

export function createStore(path: string, warn: (message: string) => void): Store {
	const directory = dirname(path);
	const temporaryPrefix = `${basename(path)}.`;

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
			const file = await open(path, 'r+');
			try {
				await file.truncate(0);
				await file.sync();
			} finally {
				await file.close();
			}
			return;
		}
		await syncDirectory();
	}

	async function removeStaleTemporaries(): Promise<void> {
		let names: string[];
		try {
			names = await readdir(directory);
		} catch (error) {
			if (missing(error)) return;
			throw error;
		}
		for (const name of names) {
			if (name.startsWith(temporaryPrefix) && name.endsWith('.tmp')) {
				await unlink(join(directory, name)).catch(() => undefined);
			}
		}
	}

	async function replace(permission: Permission): Promise<void> {
		const temporary = `${path}.${randomUUID()}.tmp`;
		try {
			await mkdir(directory, { recursive: true });
			const file = await open(temporary, 'wx', 0o600);
			try {
				await file.writeFile(serializePermission(permission), 'utf8');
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

	/**
	 * The last step when no new file can be made: the old file is emptied and the facts are written into it, in place.
	 * That is not atomic, and it is what is left when the process dies in the middle of it: the file is empty, or holds
	 * the front of one line of facts, and never any text (the text is gone at the first step, and the facts have none).
	 * The next start finds a file that is not a state file, discards it, and starts with no permission. Only the facts
	 * are lost then, which is also what `discard` leaves.
	 */
	async function overwrite(permission: Permission): Promise<void> {
		const file = await open(path, 'r+');
		try {
			await file.truncate(0);
			await file.writeFile(serializePermission(permission), 'utf8');
			await file.sync();
		} finally {
			await file.close();
		}
	}

	async function keepFactsOnly(permission: Permission): Promise<void> {
		const facts = withoutText(permission);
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
			await replace(permission);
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
