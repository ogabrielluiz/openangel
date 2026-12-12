import { randomUUID } from 'node:crypto';
import { constants } from 'node:fs';
import type { Stats } from 'node:fs';
import { lstat, mkdir, open, readdir, rename, unlink } from 'node:fs/promises';
import { basename, dirname, join } from 'node:path';

function missing(error: unknown): boolean {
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

	return {
		discard: () => discard(path),
		overwrite: (content: string) => overwrite(path, content),
		ownsTemporary, replace, temporaryPaths,
		syncDirectory: () => syncDirectory(directory),
	};
}
