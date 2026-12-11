export type Dish = {
	readonly name: string;
	readonly what: string;
	readonly price: string;
	/** The singular words Bento looks for in the text it holds. */
	readonly words: readonly string[];
};

/** Today's menu, made up for the demo. The first dish is today's pick. */
export const MENU: readonly Dish[] = [
	{ name: 'Caesar salad', what: 'Romaine, parmesan, sourdough croutons', price: '11.00', words: ['salad'] },
	{ name: 'Green curry with jasmine rice', what: 'Thai green curry, chicken, Thai basil', price: '13.50', words: ['thai', 'curry', 'rice'] },
	{ name: 'Miso ramen', what: 'Noodle soup, soft egg, spring onion', price: '13.00', words: ['noodle', 'soup', 'ramen'] },
	{
		name: 'Tomato soup and grilled cheese',
		what: 'Tomato soup with a grilled cheese sandwich',
		price: '10.50',
		words: ['soup', 'sandwich', 'tomato'],
	},
	{ name: 'Chicken katsu sandwich', what: 'Crisp chicken, cabbage, milk bread', price: '11.50', words: ['sandwich', 'chicken'] },
	{ name: 'Teriyaki salmon bowl', what: 'Salmon, rice, pickled ginger', price: '14.00', words: ['salmon', 'rice', 'bowl'] },
	{ name: 'Margherita flatbread', what: 'Tomato, mozzarella, basil', price: '10.00', words: ['flatbread', 'pizza'] },
	{ name: 'Falafel wrap', what: 'Falafel, tahini, pickles', price: '9.50', words: ['falafel', 'wrap'] },
];

export const TODAYS_PICK = 0;
