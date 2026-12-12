import { createHash } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import type { Permission } from './core/model.ts';
import { isHandle, isRecord } from './core/parse.ts';
import { diskFile, ownedMetadata } from './core/store.ts';
import { OpenAngelError } from './registration.js';

type Receipt = { id: string; received: number; state: 'revoked' | 'ended' | 'expired' | 'cleared' };

function receipt(permission: Permission | null): Receipt | null {
	if (!permission) return null;
	const { id, received, held } = permission;
	const state = held.kind === 'expired' && held.over ? 'ended'
		: held.kind === 'revoked' || held.kind === 'cleared' ? held.kind : 'expired';
	return { id, received, state };
}

function restore(value: unknown): Permission | null {
	if (value === null) return null;
	if (isRecord(value) && Object.keys(value).length === 3 && isHandle(value.id) &&
		typeof value.received === 'number' && Number.isSafeInteger(value.received) && value.received >= 0) {
		const { id, received, state } = value;
		if (state === 'revoked' || state === 'cleared') return { id, received, held: { kind: state } };
		if (state === 'expired' || state === 'ended') return { id, received, held: { kind: 'expired', over: state === 'ended' } };
	}
	throw new OpenAngelError('Invalid permission receipt.');
}

export async function receipts(path: string, context: readonly (string | number)[]) {
	if (!path || !path.trim()) throw new OpenAngelError('Provide a private receipt path.');
	const target = resolve(path);
	const file = diskFile(target);
	const binding = createHash('sha256').update(JSON.stringify(context)).digest('hex');
	const format = 'openangel-receipt-1';
	let initial: Permission | null = null;
	try {
		const info = await ownedMetadata(target);
		if (info) {
			if (info.size > 4096) throw new Error();
			const saved: unknown = JSON.parse(await readFile(target, 'utf8'));
			if (!isRecord(saved) || Object.keys(saved).length !== 3 || saved.format !== format || saved.binding !== binding) throw new Error();
			initial = restore(saved.permission);
		}
	} catch {
		throw new OpenAngelError('Untrusted or mismatched receipt. Keep this connection offline.');
	}
	async function write(permission: Permission | null): Promise<void> {
		try {
			await file.replace(JSON.stringify({ format, binding, permission: receipt(permission) }));
			await file.syncDirectory();
		} catch {
			throw new OpenAngelError('Receipt write failed. Keep this connection offline.');
		}
	}
	return {
		initial, beginRead: () => write(null),
		save: (permission: Permission | null, reading: boolean) => write(reading ? null : permission),
	};
}
