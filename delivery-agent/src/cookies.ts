/** The values a `Cookie` header holds under one name, in the order they come. */
export function cookieValues(header: string | undefined, name: string): readonly string[] {
	if (header === undefined) return [];
	const found: string[] = [];
	for (const pair of header.split(';')) {
		const cut = pair.indexOf('=');
		if (cut > 0 && pair.slice(0, cut).trim() === name) found.push(pair.slice(cut + 1).trim());
	}
	return found;
}

export type CookieOptions = {
	readonly path: string;
	/** Seconds the browser keeps it. 0 asks the browser to forget it. */
	readonly maxAge?: number;
};

/** A `Set-Cookie` value. Bento's cookies are never readable by a script and never sent along with a post from another site. */
export function setCookie(name: string, value: string, options: CookieOptions): string {
	const age = options.maxAge === undefined ? '' : `; Max-Age=${options.maxAge}`;
	return `${name}=${value}; Path=${options.path}${age}; HttpOnly; SameSite=Lax`;
}
