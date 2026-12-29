// The one standard of a change on the Activity page. Every change, whatever it is about, is a fact:
//
//   icon · label | what it is now (small: what it was, how, when) | amount
//
// A part that is missing takes no room. A new kind of change needs only an icon in ICONS; without one it still
// shows in the same shape. Nothing on the page writes a change in another way.
import type { IconName } from '#lib/ui/Icon.svelte';
import { categoryOf, type Change } from './entries.ts';

export type Say = {
	/** What it is now, or who or what it is about. */ text: string;
	/** What it was. */ was?: string;
	/** One quiet word on it: "Linked", "very sure". */ how?: string;
	amount?: string;
	/** `text` and `was` are categories, or `text` is a person. */ as?: 'category' | 'person';
	/** It is gone: `text` is what was there. */ gone?: boolean;
};
export type Fact = { icon: IconName; label: string; says: Say[] };

const ICONS: Record<string, IconName> = {
	Category: 'tag', Note: 'note', Name: 'pencil', 'Counts as': 'swap', Review: 'checkcircle', Payment: 'card', Trip: 'plane', Vehicle: 'car',
	Split: 'users', 'Paid back': 'cash', Bill: 'receipt', Transfer: 'swap', Refund: 'undo', Parts: 'layers', 'Your part': 'layers',
	Shop: 'store', 'Bill date': 'calendar', Total: 'cash', Tax: 'percent', Quantity: 'hash', Rate: 'tag', Price: 'cash', For: 'users', Item: 'list', 'Whole bill split': 'users'
};
export const iconOf = (label: string): IconName => ICONS[label] ?? 'info';

const NOTHING = new Set(['Not set', 'No category', 'No vehicle', 'Nobody', '']);
const RUPEES = String.raw`[-−+]?₹[\d,]+(?:\.\d+)?`;
const AMOUNT = new RegExp(`^${RUPEES}$`);
const BILL = new RegExp(String.raw`^(Linked|Suggested|Unlinked|Removed|Items or split edited): (.+?)(?: (${RUPEES}))?(?:, (\d\d-[A-Z][a-z]{2}(?:-\d{2}(?:\d{2})?)?))?(?: \(([a-z ]+)\))?$`);
const PERSON = new RegExp(`^(Added|Removed) (.+?)(?: (${RUPEES}))?$`);
const PAID = new RegExp(String.raw`^(.+?) (paid back|marked as not paid back)(?: (${RUPEES}))?$`);
const MATCH = new RegExp(String.raw`^(No longer matched with|Matched with|Might match|Not a match with) (.+?) (${RUPEES}) \((.*)\)$`);
const MATCHED: Record<string, string> = { 'Matched with': 'Matched', 'Might match': 'Maybe', 'No longer matched with': 'Taken apart', 'Not a match with': 'Not a match' };
const TRIP = /^(Added to|Taken out of) (.+)$/;

function say(c: Change): { label: string; says: Say[] } {
	const one = (s: Say, label = c.label) => ({ label, says: [s] });
	if (c.from !== null && c.to !== null) {
		const as = c.label === 'Category' ? ('category' as const) : undefined;
		if (NOTHING.has(c.to)) return NOTHING.has(c.from) ? one({ text: c.to || 'Not set' }) : one({ text: c.from, gone: true, how: 'Removed', as });
		const was = NOTHING.has(c.from) ? undefined : c.from;
		const share = /^(.+)'s share$/.exec(c.label);
		if (share) return one({ text: share[1], as: 'person', amount: c.to, how: was && `was ${was}` }, 'Split');
		if (AMOUNT.test(c.to)) return one({ text: '', amount: c.to, how: was && `was ${was}` });
		return one({ text: c.to, was, as });
	}
	const t = c.text ?? '';
	let m: RegExpExecArray | null;
	if (c.label === 'Bill' && (m = BILL.exec(t))) {
		const how = [m[1] === 'Items or split edited' ? 'Items or split edited' : m[1], m[5]].filter(Boolean).join(', ');
		return one({ text: m[2] === 'Bill' ? 'Photo' : m[2], amount: m[3], how, gone: m[1] === 'Removed' || m[1] === 'Unlinked' });
	}
	if (c.label === 'Split' && (m = PERSON.exec(t))) return one({ text: m[2], amount: m[3], as: 'person', ...(m[1] === 'Removed' ? { gone: true, how: 'Removed' } : {}) });
	if (c.label === 'Paid back' && (m = PAID.exec(t))) return one({ text: m[1], amount: m[3], as: 'person', how: m[2] === 'paid back' ? '' : 'Not paid back' });
	if ((c.label === 'Transfer' || c.label === 'Refund') && (m = MATCH.exec(t))) return one({ text: m[2], amount: m[3], how: [MATCHED[m[1]], m[4]].filter(Boolean).join(' · '), gone: m[1].startsWith('No') });
	if (c.label === 'Trip' && (m = TRIP.exec(t))) return one({ text: m[2], ...(m[1] === 'Added to' ? {} : { gone: true, how: 'Taken out' }) });
	if (c.label === 'Note' && t.startsWith('Removed ')) return one({ text: t.slice(8), gone: true, how: 'Removed' });
	if (c.label === 'Name' && t.startsWith('Shown as ')) return one({ text: t.slice(9) });
	if (c.label === 'Review') return one({ text: 'Reviewed' });
	if (c.label === 'Item' && (m = /^(Added|Removed)(?: (.+))?$/.exec(t))) return one({ text: m[1], amount: m[2] });
	if (c.label === 'Lines') {
		const parts = t.split(' · ').map((p) => new RegExp(`^(.+) (${RUPEES})$`).exec(p));
		if (parts.every(Boolean)) return { label: 'Parts', says: parts.map((p) => ({ text: p![1], amount: p![2], as: p![1] === 'Lent' ? undefined : ('category' as const) })) };
		return { label: 'Parts', says: [{ text: t }] };
	}
	return one({ text: t });
}

/** The changes of one payment (or of one item of its bill), each kind once, in the order they came. */
export function factsOf(changes: Change[]): Fact[] {
	const out: Fact[] = [];
	for (const c of changes) {
		const { label, says } = say(c);
		const at = out.find((f) => f.label === label);
		if (at) at.says.push(...says);
		else out.push({ icon: iconOf(label), label, says });
	}
	for (const f of out) {
		// A bill that was linked and then split in one go is one bill.
		if (f.label === 'Bill') f.says = f.says.filter((s, i) => s.how !== 'Items or split edited' || !f.says.some((x, k) => k !== i && x.text === s.text && (x.how !== s.how || k < i)));
		// Who owes what stands under Split already: what is left is your own part.
		if (f.label === 'Parts' && f.says.some((s) => s.text === 'Lent') && out.some((x) => x.label === 'Split')) {
			f.says = f.says.filter((s) => s.text !== 'Lent');
			f.label = 'Your part';
		}
	}
	return out.filter((f) => f.says.length);
}

/** The one short line of a closed row: the most telling fact, and how many more. */
export function gistOf(changes: Change[]): { fact: Fact; say: Say; more: number } | null {
	const all = factsOf(changes);
	const told = all.filter((f) => f.label !== 'Review');
	const list = told.length ? told : all;
	return list.length ? { fact: list[0], say: list[0].says[0], more: list.length - 1 } : null;
}

export const isCategory = (s: Say) => s.as === 'category' && !NOTHING.has(s.text);
export { categoryOf };
