import { lineShares } from './maths.ts';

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

/** The same in the pill itself: "2" pieces, else "67%". Nothing when all parts are the same. */
export function inPill(part: number, parts: number[], qty = 1): string {
	const total = parts.reduce((a, b) => a + b, 0);
	if (parts.length < 2 || parts.every((p) => Math.abs(p - parts[0]) < 0.02)) return '';
	const said = howMuch(part, total, qty);
	return / of \d/.test(said) ? said.split(' ')[0] : `${Math.round((part / total) * 100)}%`;
}

type Part = { name: string; amount: number };
type Bill = { items?: { line: number; amount: number }[]; assign?: Record<string, { people?: string[]; me?: boolean; mode?: string; values?: Record<string, number> }> | null };
type Split = { myShare?: number; people: { person: string; share: number }[]; detail?: { whole?: unknown; items?: unknown[]; overrides?: Record<string, number>; derived?: boolean } | null };

/**
 * Who had how much of each item of a split payment, by line. The saved split of the items when it says so.
 * Else (split as a whole by percent, amount or shares, or with totals typed by hand) an estimate: who is on the
 * item, each with the part that the final amounts give.
 */
export function itemParts(bill: Bill, split: Split): Record<number, Part[]> {
	const items = (bill.items ?? []).filter((i) => Number(i.amount) > 0);
	const { detail } = split;
	const byItem = !!detail?.items?.length && !detail.whole;
	const pays: Record<string, number> = { You: Math.max(0, Number(split.myShare) || 0) };
	for (const p of split.people) pays[p.person] = Math.max(0, Number(p.share) || 0);
	const all = Object.keys(pays).filter((n) => pays[n] > 0);
	const picked = !detail?.whole && Object.values(bill.assign ?? {}).some((a) => a.people?.length);
	const out: Record<number, Part[]> = {};
	for (const it of items) {
		const amount = Number(it.amount);
		const a = bill.assign?.[it.line];
		const low = (a?.people ?? []).map((n) => n.toLowerCase());
		const on = [...(a?.me === false ? [] : ['You']), ...split.people.map((p) => p.person).filter((n) => low.includes(n.toLowerCase()))];
		const who = picked && on.length ? on : all;
		out[it.line] = byItem
			? lineShares(detail, it.line, amount)
			: lineShares({ people: who, items: [{ line: it.line, people: who, mode: picked && a?.mode ? a.mode : 'even', values: a?.values ?? {} }] }, it.line, amount);
		out[it.line] = out[it.line].filter((p) => p.amount > 0);
		// Nobody is ticked: it is yours, as everywhere else.
		if (byItem && !out[it.line].length) out[it.line] = [{ name: 'You', amount }];
	}
	if (byItem && !Object.keys(detail?.overrides ?? {}).length) return out;
	// The final amounts are what everybody agreed on: the parts of a shared item follow them.
	const sum = (xs: number[]) => xs.reduce((a, b) => a + b, 0);
	const total = sum(items.map((i) => Number(i.amount)));
	const paid = sum(Object.values(pays));
	const had = (n: string) => sum(Object.values(out).flatMap((ps) => ps.filter((p) => p.name === n).map((p) => p.amount)));
	// Items split by hand stay as they were split, but for totals that tell another story.
	const near = byItem && !detail?.derived ? 0.08 : 0.03;
	if (!(paid > 0) || all.every((n) => Math.abs(had(n) / total - pays[n] / paid) < near)) return out;
	for (let round = 0; round < 10; round++) {
		const times = Object.fromEntries(Object.keys(pays).map((n) => [n, had(n) > 0 ? ((pays[n] / paid) * total) / had(n) : 1]));
		for (const it of items) {
			const now = out[it.line].map((p) => ({ name: p.name, amount: p.amount * (times[p.name] ?? 1) }));
			const s = sum(now.map((p) => p.amount));
			if (s > 0) out[it.line] = now.map((p) => ({ name: p.name, amount: (p.amount * Number(it.amount)) / s })).filter((p) => p.amount > 0.004);
		}
	}
	return out;
}
