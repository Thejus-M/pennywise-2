// Pennywise 1 draws a category as one glyph; Pennywise 2 names a category by
// key ("food_out.delivery") and sometimes an icon name. This picks the glyph.

const BY_KEY: Record<string, string> = {
	salary: '💼',
	business: '🏪',
	returns: '📈',
	rent_in: '🏠',
	rewards: '🎁',
	gifts_in: '🎁',
	other_in: '➕',
	refund: '↩',
	reimbursement: '🧾',
	housing: '🏠',
	bills: '💡',
	groceries: '🛒',
	food_out: '🍽',
	transport: '🚌',
	vehicle: '🚗',
	health: '💊',
	insurance: '🛡',
	personal: '🧴',
	fitness: '🏋',
	subscriptions: '🔁',
	shopping: '🛍',
	entertainment: '🎬',
	travel: '✈',
	education: '🎓',
	family: '👪',
	fees: '🏦',
	loan_cost: '🏦',
	tax: '🧮',
	misc: '⊞',
	transfer: '⇄',
	invest: '📊',
	people: '👥',
	flatmates: '👥',
	adjust: '±'
};

const BY_ICON: Record<string, string> = {
	moon: '🌙',
	coffee: '☕',
	car: '🚗',
	bike: '🚲',
	phone: '📱',
	wifi: '📶',
	bolt: '⚡',
	gift: '🎁',
	home: '🏠',
	heart: '❤',
	book: '📘',
	plane: '✈'
};

/** The glyph for a Pennywise 2 icon name or category key ("" when none fits). */
export function iconGlyph(iconOrKey: string | null | undefined): string {
	const s = String(iconOrKey ?? '');
	if (!s) return '';
	if (BY_ICON[s]) return BY_ICON[s];
	return BY_KEY[s.split('.')[0]] ?? '';
}

const GLYPH_ICON: Record<string, string> = {
	'💼': 'work', '🏪': 'store', '📈': 'chart', '🏠': 'house', '🎁': 'gift', '➕': 'plus', '↩': 'back',
	'🧾': 'receipt', '💡': 'bulb', '🛒': 'cart', '🍽': 'food', '🚌': 'bus', '🚗': 'car', '💊': 'pill',
	'🛡': 'shield', '🧴': 'bottle', '🏋': 'gym', '🔁': 'repeat', '🛍': 'bag', '🎬': 'film', '✈': 'plane',
	'🎓': 'cap', '👪': 'family', '🏦': 'bank', '🧮': 'calc', '•': 'dot', '⊞': 'grid', '?': 'help', '⇄': 'swap', '📊': 'chart',
	'👥': 'people', '±': 'pm', '🌙': 'moon', '☕': 'coffee', '🚲': 'bike', '📱': 'phone', '📶': 'wifi',
	'⚡': 'bolt', '❤': 'heart', '📘': 'book', '↓': 'down', '↑': 'up'
};

/** The line icon for a glyph ("" when there is none: show the glyph itself). */
export function glyphIcon(glyph: string | null | undefined): string {
	const g = String(glyph ?? '').replace(/️/g, '').trim();
	return GLYPH_ICON[g] ?? '';
}
