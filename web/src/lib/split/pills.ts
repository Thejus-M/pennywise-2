/** The widths of the parts of one item: the smallest is a circle of `unit`, and a part twice as big is twice as wide. */
export function pillWidths(amounts: number[], unit: number): number[] {
	const min = Math.min(...amounts.filter((a) => a > 0));
	const times = amounts.map((a) => (a > 0 && Number.isFinite(min) ? a / min : 1));
	// A very small part next to a big one: the row keeps its size.
	const over = Math.max(1, times.reduce((a, b) => a + b, 0) / 8);
	return times.map((t) => Math.round(Math.max(1, t / over) * unit));
}

/** "2 of 3" when the item was bought in whole pieces and the part is some of them, else "all of it" or "40%". */
export function howMuch(part: number, total: number, qty = 1): string {
	if (!(total > 0) || part >= total - 0.005) return qty > 1 && Number.isInteger(qty) ? `all ${qty}` : 'all of it';
	const n = (part / total) * qty;
	if (qty > 1 && Number.isInteger(qty) && Math.round(n) > 0 && Math.abs(n - Math.round(n)) < 0.02) return `${Math.round(n)} of ${qty}`;
	return `${Math.round((part / total) * 1000) / 10}%`;
}
