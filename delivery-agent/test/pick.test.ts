import assert from 'node:assert/strict';
import { test } from 'node:test';
import { MENU, TODAYS_PICK } from '../src/menu.ts';
import type { Dish } from '../src/menu.ts';
import { pickDish } from '../src/pick.ts';

const TEXT_ONE = 'I like Thai curries and noodle soups for lunch.';
const TEXT_TWO = 'These days I prefer soups and sandwiches for weekday lunches.';
const pick = (text: string | null) => pickDish(MENU, TODAYS_PICK, text);
const name = (text: string | null) => pick(text).dish.name;

test('the first text of the demo gives the green curry and names the words it matched', () => {
	assert.deepEqual([name(TEXT_ONE), pick(TEXT_ONE).matched], ['Green curry with jasmine rice', ['Thai', 'curries']]);
});

test('the second text gives the tomato soup and names soups and sandwiches', () => {
	assert.deepEqual([name(TEXT_TWO), pick(TEXT_TWO).matched], ['Tomato soup and grilled cheese', ['soups', 'sandwiches']]);
});

test('a text with no dish word, an empty text, and no text give today’s pick with nothing matched', () => {
	for (const text of ['I like to walk by the sea.', '', '   ', null]) {
		assert.deepEqual(pick(text), { dish: MENU[TODAYS_PICK], matched: [] }, String(text));
	}
});

test('a tie goes to the earlier dish', () => {
	const a: Dish = { name: 'A', what: '', price: '1', words: ['alpha', 'beta'] };
	const b: Dish = { name: 'B', what: '', price: '1', words: ['beta', 'gamma'] };
	assert.equal(pickDish([a, b], 0, 'beta alpha gamma').dish.name, 'A');
	assert.equal(pickDish([b, a], 0, 'beta alpha gamma').dish.name, 'B');
	assert.equal(pickDish([a, b], 0, 'gamma beta').dish.name, 'B');
});

test('a plural counts as its singular, in every form a dish word takes', () => {
	assert.equal(pick('curries').dish.name, 'Green curry with jasmine rice');
	assert.equal(pick('sandwiches').matched[0], 'sandwiches');
	assert.equal(pick('tomatoes and tomatos').matched.length > 0, true);
	assert.equal(pick('flatbreads').dish.name, 'Margherita flatbread');
	assert.equal(pick('wraps').dish.name, 'Falafel wrap');
	assert.equal(pick('salads').dish.name, 'Caesar salad');
});

test('a word counts once, however often the text says it, and in any case', () => {
	const once = pick('soup soup soup');
	assert.deepEqual(once.matched, ['soup']);
	assert.equal(pick('SOUP and Soups').dish.name, 'Miso ramen');
	assert.deepEqual(pick('NOODLE').matched, ['NOODLE']);
	assert.equal(pick('rice rice rice rice').dish.name, 'Green curry with jasmine rice');
});

test('only whole words match', () => {
	for (const text of ['soupy', 'unthaied', 'ricercar', 'wrapped', 'saladin', 'bowlers']) {
		assert.deepEqual(pick(text).matched, [], text);
	}
});

test('words are found between punctuation and in any script', () => {
	assert.deepEqual(pick('thai,curry;rice!').matched, ['thai', 'curry', 'rice']);
	assert.deepEqual(pick('Thai-curry').matched, ['Thai', 'curry']);
	assert.deepEqual(pick('日本語 ramen です').matched, ['ramen']);
});

test('the words named are in the order the text writes them, whatever the dish lists first', () => {
	assert.deepEqual(pick('rice and curry and thai').matched, ['rice', 'curry', 'thai']);
});

test('the pick is a pure function of the menu, the position of today’s pick, and the text', () => {
	assert.deepEqual(pick(TEXT_ONE), pick(TEXT_ONE));
	assert.equal(pickDish(MENU, 7, 'nothing here').dish.name, 'Falafel wrap');
	assert.throws(() => pickDish([], 0, 'soup'), /empty/);
});

test('every dish of the menu can be picked by its own words', () => {
	for (const dish of MENU) assert.equal(pick(dish.words.join(' ')).dish.name, dish.name, dish.name);
});
