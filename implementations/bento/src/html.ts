const ESCAPES: Readonly<Record<string, string>> = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#x27;' };

export function escapeHtml(value: string): string {
	return value.replace(/[&<>"']/g, (character) => ESCAPES[character] ?? character);
}

/**
 * The class is not exported, so nothing outside this file can build one, and the `#` member makes the type nominal: an
 * object with a `text` of its own is not one. The only way to get markup is `html`, `join`, or `NOTHING`.
 */
class MarkupText {
	readonly #made = true;
	readonly text: string;

	constructor(text: string) {
		this.text = text;
	}
}

/** Text that is markup on purpose. A string from data is never one. */
export type Markup = MarkupText;

export type Part = string | number | Markup;

const show = (part: Part): string => (part instanceof MarkupText ? part.text : escapeHtml(String(part)));

/**
 * A template for a page. Whatever is put into it is escaped unless it is already `Markup`, so a value that is data
 * cannot become markup by being forgotten. To say that something is markup, build it with `html` too.
 * Only a template literal may be passed as `strings`: write it as a tag, html`...`, and never call `html` with a
 * string, or an array made to look like one, from data. The type cannot tell the two apart.
 */
export function html(strings: TemplateStringsArray, ...values: readonly Part[]): Markup {
	let text = strings[0] ?? '';
	values.forEach((value, index) => {
		text += show(value) + (strings[index + 1] ?? '');
	});
	return new MarkupText(text);
}

/** Markup made of several pieces of markup, with markup between them. */
export function join(parts: readonly Markup[], separator: Markup): Markup {
	return new MarkupText(parts.map((part) => part.text).join(separator.text));
}

export const NOTHING: Markup = new MarkupText('');
