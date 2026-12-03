import { createHash, randomBytes } from 'node:crypto';
import { cookieValues, setCookie } from './cookies.ts';

/**
 * Bento's own name. A browser sends a cookie to every port of one host, so a name a personal agent might use for its
 * own (`oa_session`) would take the place of the person's sign-in there.
 */
export const SESSION_COOKIE = 'bento_session';

export function newSession(): string {
	return randomBytes(24).toString('base64url');
}

function digest(value: string): string {
	return createHash('sha256').update(value).digest('hex');
}

export function sameSession(held: string, offered: string): boolean {
	return digest(held) === digest(offered);
}

export function sessionCookie(session: string): string {
	return setCookie(SESSION_COOKIE, session, { path: '/' });
}

export function sessionsIn(header: string | undefined): readonly string[] {
	return cookieValues(header, SESSION_COOKIE);
}
