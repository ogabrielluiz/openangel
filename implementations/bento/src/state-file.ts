import { isHandle, isRecord, fail, ok, parseAnswer } from '../../../sdks/typescript/src/core/parse.ts';
import type { Parsed } from '../../../sdks/typescript/src/core/parse.ts';
import { isOver } from '../../../sdks/typescript/src/core/model.ts';
import type { Held, Permission } from '../../../sdks/typescript/src/core/model.ts';
import { formatInstant } from '../../../sdks/typescript/src/core/time.ts';

const FORMAT = 3;

export function serializePermission(permission: Permission): string {
	const { held } = permission;
	const heldFacts =
		held.kind === 'active'
			? { kind: held.kind, version: held.version, useBy: formatInstant(held.useBy) }
			: { kind: held.kind };
	const header = JSON.stringify({
		format: FORMAT,
		id: permission.id,
		held: heldFacts,
		over: isOver(permission),
		received: permission.received,
	});
	return held.kind === 'active' ? `${header}\n${held.text}` : header;
}

function parseHeld(raw: unknown, text: string | undefined, over: boolean): Parsed<Held> {
	if (!isRecord(raw)) return fail('held is not an object');
	if (raw['kind'] !== 'active') {
		if (text !== undefined) return fail('a state without an answer carries text');
		switch (raw['kind']) {
			case 'expired':
				return ok({ kind: 'expired', over });
			case 'cleared':
				return over ? fail('a cleared state is not over') : ok({ kind: 'cleared' });
			case 'revoked':
				return over ? ok({ kind: 'revoked' }) : fail('a revoked permission is not over');
			default:
				return fail('held.kind is unknown');
		}
	}
	if (over) return fail('active state contradicts its facts');
	const answer = parseAnswer({ text, version: raw['version'], useBy: raw['useBy'] });
	return answer.ok ? ok({ kind: 'active', ...answer.value }) : fail(`the stored answer is invalid: ${answer.error}`);
}

export function parseStateFile(raw: unknown): Parsed<Permission> {
	if (typeof raw !== 'string') return fail('state file is not text');
	const cut = raw.indexOf('\n');
	const headerText = cut < 0 ? raw : raw.slice(0, cut);
	const text = cut < 0 ? undefined : raw.slice(cut + 1);
	let header: unknown;
	try {
		header = JSON.parse(headerText);
	} catch {
		return fail('state file header is not JSON');
	}
	if (!isRecord(header) || header['format'] !== FORMAT) return fail('state file format is unknown');
	const { id, over, received } = header;
	if (!isHandle(id)) return fail('permission id is invalid');
	if (typeof over !== 'boolean') return fail('over is not a boolean');
	if (typeof received !== 'number' || !Number.isSafeInteger(received) || received < 0) return fail('received is invalid');
	const held = parseHeld(header['held'], text, over);
	if (!held.ok) return fail(held.error);
	const { value } = held;
	if (value.kind === 'active' && received < value.version) return fail('active state contradicts its facts');
	return ok({ id, held: value, received });
}
