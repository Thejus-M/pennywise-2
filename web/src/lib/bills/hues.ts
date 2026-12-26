// The colour of each card on the limit bars: the colour of its bank. More cards of one bank are steps of that
// colour, so that a card is still told from its neighbour; its number stands beside it.
type Card = { accountId: string; bank: string; percent?: number };
const OWN: Record<string, string> = { ICICI: '--bank-icici', AXIS: '--bank-axis', HDFC: '--bank-hdfc', SBI: '--bank-sbi' };
const REST = ['--card-3', '--card-4', '--card-7', '--card-6'];
/** The first card has the colour itself, the second a light one, the third a deep one. */
const STEPS = ['', '58%, white', '62%, black'];

export function cardHues(cards: Card[]): Map<string, string> {
	const out = new Map<string, string>();
	const seen = new Map<string, number>();
	const others: string[] = [];
	// By the account, not by what is used: a payment must not change a card's colour.
	for (const c of [...cards].sort((a, b) => (a.accountId < b.accountId ? -1 : 1))) {
		const bank = c.bank.toUpperCase();
		const n = seen.get(bank) ?? 0;
		seen.set(bank, n + 1);
		if (!OWN[bank] && !others.includes(bank)) others.push(bank);
		const base = OWN[bank] ? `var(${OWN[bank]})` : `var(${REST[others.indexOf(bank) % REST.length]})`;
		const step = STEPS[Math.min(n, STEPS.length - 1)];
		out.set(c.accountId, step ? `color-mix(in oklab, ${base} ${step})` : base);
	}
	return out;
}
/** Cards of one bank stand together. */
export function byBank<T extends Card>(cards: T[]): T[] {
	const first = new Map<string, number>();
	cards.forEach((c, i) => first.has(c.bank) || first.set(c.bank, i));
	return cards.map((c, i) => ({ c, i })).sort((a, b) => first.get(a.c.bank)! - first.get(b.c.bank)! || a.i - b.i).map((x) => x.c);
}
