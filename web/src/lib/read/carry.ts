// A split made on the items that this device read goes over to the items of the server's full reading.
import type { Draft, Line, Tick } from '../split/state.ts';

/** What the user made on a photo before the server read it. */
export type Held = { shop: string; date: string; total: number; lines: Line[]; draft: Draft };

const key = (s: string) => s.toLowerCase().replace(/[^\p{L}\d]/gu, '');
/** 0 to 1: how many pairs of letters two names share. */
function like(a: string, b: string): number {
	const pairs = (s: string) => new Set(Array.from({ length: Math.max(0, s.length - 1) }, (_, i) => s.slice(i, i + 2)));
	const [x, y] = [pairs(key(a)), pairs(key(b))];
	if (!x.size || !y.size) return 0;
	return (2 * [...x].filter((p) => y.has(p)).length) / (x.size + y.size);
}
const near = (a: number, b: number) => Math.abs(a - b) < 0.06;

/**
 * Who had each line of the full reading. `sure`: each item has one partner with the same amount and a name
 * that can be the same, none is left over, and the total is the same. Else the user looks at it once:
 * a line with no partner has nobody yet.
 */
export function carry(h: Held, lines: Line[], total: number): { draft: Draft; sure: boolean; odd: number[] } {
	const left = new Set(h.lines);
	const pick = new Map<number, Line>();
	const all = lines.flatMap((l) => h.lines.map((m) => ({ l, m, same: near(l.amount, m.amount), like: like(l.description, m.description) })));
	// The best pairs first: the same amount and name, then the same name, then an amount that stands once.
	const once = (v: number, of: Line[]) => of.filter((x) => near(x.amount, v)).length === 1;
	const rate = (x: (typeof all)[number]) => (x.same && x.like >= 0.35 ? 3 + x.like : x.like >= 0.7 ? 2 + x.like : x.same && once(x.l.amount, lines) && once(x.m.amount, h.lines) ? 1 + x.like : 0);
	for (const x of all.map((x) => ({ ...x, n: rate(x) })).filter((x) => x.n).sort((a, b) => b.n - a.n)) {
		if (pick.has(x.l.line) || !left.has(x.m)) continue;
		pick.set(x.l.line, x.m);
		left.delete(x.m);
	}
	const odd = lines.filter((l) => !pick.has(l.line)).map((l) => l.line);
	const items: Tick[] = lines.map((l) => {
		const m = pick.get(l.line);
		const t = m && h.draft.items.find((x) => x.line === m.line);
		return t ? { ...t, line: l.line, people: [...t.people], values: { ...t.values } } : { line: l.line, people: [], mode: 'even', values: {} };
	});
	const same = lines.every((l) => pick.has(l.line) && near(pick.get(l.line)!.amount, l.amount));
	return { draft: { ...h.draft, items, overrides: {} }, sure: same && !left.size && near(total, h.total), odd };
}

/** The picks as the bill keeps them (`bill.assign`), each with the category that its item has on the bill.
 *  A line that nobody has is the payer's. */
export function picksOf(d: Draft, bill?: { items?: any[]; assign?: Record<number, any> } | null) { // eslint-disable-line @typescript-eslint/no-explicit-any
	return d.items.map((t) => {
		const it = bill?.assign?.[Number(t.line)] ?? bill?.items?.find((x) => x.line === t.line);
		return {
			line: Number(t.line), category: String(it?.category ?? ''), subcategory: String(it?.subcategory ?? ''),
			people: t.people.filter((n) => n !== 'You'), me: !t.people.length || t.people.includes('You'),
			...(t.mode !== 'even' ? { mode: t.mode, values: { ...t.values } } : {})
		};
	});
}
/** How tax on top is shared: `equal` when nothing is said. */
export const extrasOf = (d: Draft): 'equal' | 'percent' => d.extras?.mode ?? 'equal';
