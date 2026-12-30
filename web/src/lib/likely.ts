// The categories that a payment most probably gets: one tap in place of three.
/* eslint-disable @typescript-eslint/no-explicit-any */
export type Choice = { category: string; sub: string; why?: 'ai' | 'payee' };

const isMove = (t: any) => !!(t.transferId || t.transferSelf);

/** The model's answer, what this payee had last, then what money in this direction gets most. */
export function likely(t: any, all: any[], known: { name: string; subcategories?: string[] }[], max = 6): Choice[] {
	const subs = new Map(known.map((c) => [c.name, new Set(c.subcategories ?? [])]));
	const out: Choice[] = [];
	const add = (category: string, sub: string, why?: Choice['why']) => {
		if (out.length >= max || !category || !subs.has(category)) return;
		if (sub && !subs.get(category)!.has(sub)) sub = '';
		if (!out.some((c) => c.category === category && c.sub === sub)) out.push({ category, sub, why });
	};
	if (t.ai?.category) add(t.ai.category, t.ai.subcategory ?? '', 'ai');
	const others = all.filter((x) => x.id !== t.id && x.category && !isMove(x) && x.refundOf === undefined && x.amount < 0 === t.amount < 0);
	let last: any = null;
	for (const x of others) if (t.groupKey && x.groupKey === t.groupKey && (!last || x.date > last.date)) last = x;
	if (last) add(last.category, last.subcategory ?? '', 'payee');
	const count = new Map<string, number>();
	for (const x of others) {
		const k = `${x.category}\u0000${x.subcategory ?? ''}`;
		count.set(k, (count.get(k) ?? 0) + 1);
	}
	for (const [k] of [...count].sort((a, b) => b[1] - a[1])) {
		const [c, s] = k.split('\u0000');
		add(c, s);
	}
	return out;
}

/** What the search field of the picker finds: every word in the group or the subcategory. */
export function findCategories(q: string, cats: { name: string; subcategories?: string[] }[]): Choice[] {
	const words = q.toLowerCase().split(/[\s›>·]+/).filter(Boolean);
	if (!words.length) return [];
	const hits: { c: Choice; rank: number }[] = [];
	for (const g of cats) {
		// A category with no name (half made, or an old one) is never a hit, and never a fault.
		if (!g || typeof g.name !== 'string' || !g.name) continue;
		for (const sub of ['', ...(g.subcategories ?? []).filter((x): x is string => typeof x === 'string')]) {
			const [group, own] = [g.name.toLowerCase(), (sub || g.name).toLowerCase()];
			if (!words.every((w) => own.includes(w) || group.includes(w))) continue;
			// The group's name alone does not list all of its parts before better hits.
			const starts = own.split(/\s+/).some((p) => p.startsWith(words[0]));
			hits.push({ c: { category: g.name, sub }, rank: own.startsWith(words[0]) ? 0 : starts ? 1 : own.includes(words[0]) ? 2 : 3 });
		}
	}
	// An income and a spend category can have one name: one hit for it (two would also break a keyed list).
	const seen = new Set<string>();
	return hits
		.sort((a, b) => a.rank - b.rank)
		.map((h) => h.c)
		.filter((c) => !seen.has(choiceText(c)) && !!seen.add(choiceText(c)));
}

export const choiceText = (c: { category: string; sub?: string }) => (c.sub ? `${c.category} › ${c.sub}` : c.category);
