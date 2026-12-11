import type { Dish } from './menu.ts';

export type Pick = {
	readonly dish: Dish;
	/** The words of the text that matched the dish, as the text wrote them, in the order they come in it. Empty for today's pick. */
	readonly matched: readonly string[];
};

const WORD = /[\p{L}\p{N}]+/gu;

/** The forms a dish word takes in a text: the word itself and its plural. */
function forms(word: string): ReadonlySet<string> {
	const found = new Set([word, `${word}s`]);
	if (/(s|x|z|ch|sh|o)$/.test(word)) found.add(`${word}es`);
	if (/[^aeiou]y$/.test(word)) found.add(`${word.slice(0, -1)}ies`);
	return found;
}

type Written = { readonly lower: string; readonly written: string };

function wordsOf(text: string): readonly Written[] {
	return [...text.matchAll(WORD)].map(([written]) => ({ lower: written.toLowerCase(), written }));
}

function matchesOf(dish: Dish, text: readonly Written[]): readonly string[] {
	const found = new Map<number, string>();
	for (const word of new Set(dish.words)) {
		const wanted = forms(word.toLowerCase());
		const index = text.findIndex((candidate) => wanted.has(candidate.lower));
		const hit = text[index];
		if (hit !== undefined) found.set(index, hit.written);
	}
	return [...found.entries()].sort(([a], [b]) => a - b).map(([, written]) => written);
}

/**
 * Counts how many of a dish's words the text holds. A plural counts as its singular, and a word counts once.
 * Most matches wins and a tie goes to the earlier dish. With no match, or no text, the pick is today's.
 */
export function pickDish(menu: readonly Dish[], todaysPick: number, text: string | null): Pick {
	const words = text === null ? [] : wordsOf(text);
	let best: Pick | undefined;
	for (const dish of menu) {
		const matched = matchesOf(dish, words);
		if (matched.length > (best?.matched.length ?? 0)) best = { dish, matched };
	}
	const fallback = menu[todaysPick] ?? menu[0];
	if (best !== undefined) return best;
	if (fallback === undefined) throw new Error('the menu is empty');
	return { dish: fallback, matched: [] };
}
