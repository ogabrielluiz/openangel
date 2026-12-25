import type { Answer, ReadBody } from './model.ts';
import { parseInstant } from './time.ts';
import type { Instant } from './time.ts';

export type Parsed<T> = { readonly ok: true; readonly value: T } | { readonly ok: false; readonly error: string };

export function ok<T>(value: T): Parsed<T> {
	return { ok: true, value };
}

export function fail<T>(error: string): Parsed<T> {
	return { ok: false, error };
}

export function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === 'object' && value !== null && !Array.isArray(value);
}

const HANDLE = /^[A-Za-z0-9_-]{1,128}$/;
// The class is built from a string: Node's type stripper rejects the line-separator escapes in a regex literal.
const FORBIDDEN_IN_LINE = new RegExp('[\\u0000-\\u001F\\u007F-\\u009F\\u2028\\u2029\\u061C\\u200E\\u200F\\u202A-\\u202E\\u2066-\\u2069]', 'u');
const NOT_WHITE_SPACE = /[^\p{White_Space}]/u;

export const MAX_ANSWER_CODE_POINTS = 1000;

export function isHandle(value: unknown): value is string {
	return typeof value === 'string' && HANDLE.test(value);
}

export function isLine(value: unknown, maxCodePoints: number): value is string {
	return (
		typeof value === 'string' &&
		value.isWellFormed() &&
		NOT_WHITE_SPACE.test(value) &&
		!FORBIDDEN_IN_LINE.test(value) &&
		[...value].length <= maxCodePoints
	);
}

function parseTime(value: unknown): Instant | undefined {
	return typeof value === 'string' ? parseInstant(value) : undefined;
}

export function parseAnswer(raw: unknown): Parsed<Answer> {
	if (!isRecord(raw)) return fail('answer is not an object');
	const { text, version, useBy } = raw;
	if (!isLine(text, MAX_ANSWER_CODE_POINTS)) return fail('answer.text is not a line of at most 1000 code points');
	if (typeof version !== 'number' || !Number.isSafeInteger(version) || version < 1) {
		return fail('answer.version is not a whole number of at least 1');
	}
	const useByAt = parseTime(useBy);
	if (useByAt === undefined) return fail('answer.useBy is not a time');
	return ok({ text, version, useBy: useByAt });
}

export function parsePermissionResponse(raw: unknown): Parsed<ReadBody> {
	if (!isRecord(raw)) return fail('body is not a JSON object');
	const { status, question, purpose, askBy, answer } = raw;
	if (status === 'revoked') return ok({ kind: 'revoked' });
	if (status === 'expired') return ok({ kind: 'expired' });
	if (status !== 'active') return fail('status is not active, revoked, or expired');
	if (typeof question !== 'string' || typeof purpose !== 'string') return fail('question and purpose must be strings');
	const askByAt = askBy === null ? null : parseTime(askBy);
	if (askByAt === undefined) return fail('askBy is not null or a time');
	if (answer === null) return ok({ kind: 'nothing' });
	const parsed = parseAnswer(answer);
	if (!parsed.ok) return fail(parsed.error);
	if (askByAt !== null && parsed.value.useBy > askByAt) return fail('answer.useBy is later than askBy');
	return ok({ kind: 'answer', answer: parsed.value });
}

export type RequestCreated = { readonly handle: string; readonly decideBy: Instant };

export function parseRequestCreated(raw: unknown): Parsed<RequestCreated> {
	if (!isRecord(raw)) return fail('body is not a JSON object');
	const { request, decideBy } = raw;
	if (!isHandle(request)) return fail('request is not a handle');
	const decideByAt = parseTime(decideBy);
	if (decideByAt === undefined) return fail('decideBy is not a time');
	return ok({ handle: request, decideBy: decideByAt });
}

export type Token = { readonly accessToken: string; readonly expiresInSeconds: number };

export function parseTokenResponse(raw: unknown): Parsed<Token> {
	if (!isRecord(raw)) return fail('token response is not an object');
	const { access_token: accessToken, token_type: tokenType, expires_in: expiresIn } = raw;
	if (typeof accessToken !== 'string' || !/^[\x21-\x7E]+$/.test(accessToken)) return fail('access_token is not usable');
	if (typeof tokenType !== 'string' || tokenType.toLowerCase() !== 'bearer') return fail('token_type is not Bearer');
	if (typeof expiresIn !== 'number' || !Number.isFinite(expiresIn) || expiresIn <= 0) {
		return fail('expires_in is not a positive number');
	}
	return ok({ accessToken, expiresInSeconds: expiresIn });
}

export type ReturnQuery = { readonly iss: string; readonly request: string; readonly permission: string | null };

export function parseReturnQuery(raw: unknown): Parsed<ReturnQuery> {
	if (typeof raw !== 'string') return fail('query is not text');
	const params = new URLSearchParams(raw);
	const issuers = params.getAll('iss');
	const requests = params.getAll('request');
	const permissions = params.getAll('permission');
	const iss = issuers[0];
	if (issuers.length !== 1 || iss === undefined) return fail('iss is missing or repeated');
	const request = requests[0];
	if (requests.length !== 1 || !isHandle(request)) return fail('request is missing, repeated, or badly shaped');
	if (permissions.length > 1) return fail('permission is repeated');
	const permission = permissions[0];
	if (permission === undefined) return ok({ iss, request, permission: null });
	if (!isHandle(permission)) return fail('permission is badly shaped');
	return ok({ iss, request, permission });
}
