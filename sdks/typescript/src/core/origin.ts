export type Origin =
	| { readonly kind: 'allowed'; readonly url: string; readonly given: string }
	| { readonly kind: 'refused'; readonly reason: string; readonly given: string };

function isLoopback(hostname: string): boolean {
	return hostname === '[::1]' || /^127(\.\d{1,3}){3}$/.test(hostname);
}

/**
 * Scheme, `//`, and a host with its port, and nothing after. The text is not asked of the URL for this, because a `#`
 * or a `?` with nothing after it leaves no trace in the URL. Capitals and a default port are an origin as given,
 * and `goTo` keeps them.
 */
const AS_TYPED = /^[a-z][a-z0-9+.-]*:\/\/[^/\\?#@]+$/i;

export function parseOrigin(text: string): Origin {
	if (/[^\x21-\x7E]/.test(text) || !AS_TYPED.test(text)) return { kind: 'refused', reason: 'not a bare origin', given: text };
	let url: URL;
	try {
		url = new URL(text);
	} catch {
		return { kind: 'refused', reason: 'not a URL', given: text };
	}
	const secure = url.protocol === 'https:' || (url.protocol === 'http:' && isLoopback(url.hostname));
	if (!secure) return { kind: 'refused', reason: 'not HTTPS and not a loopback address', given: text };
	return { kind: 'allowed', url: url.origin, given: text };
}
