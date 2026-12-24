// People I split with or paid: who owes what, names that look alike, and the text of a reminder.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { day, dayLong } from '#lib/format.ts';

export type Part = { id: string; txn: string; date: string; text: string; amount: number; of: number; settled: string; credit: string };
export type Person = { id: string; name: string; also: string[]; owes: number; count: number; lastDate: string; parts: Part[] };
export type Contact = { name: string; count: number; lastDate: string; out: number; in: number; maybeShop?: boolean };

const low = (s: string) => s.trim().toLowerCase();
const words = (s: string) => low(s).split(/[^\p{L}]+/u).filter((w) => w.length > 2);

export const open = (p: Person): Part[] => p.parts.filter((x) => !x.settled);
export const sum = (parts: { amount: number }[]): number => Math.round(parts.reduce((a, x) => a + x.amount, 0) * 100) / 100;

/** Names that can be this person: the same first word, or all words of the shorter name in the longer one. */
export function alike<T extends { name: string }>(name: string, others: T[]): T[] {
	const a = words(name);
	if (!a.length) return [];
	return others.filter((o) => {
		const b = words(o.name);
		if (!b.length || low(o.name) === low(name)) return false;
		const [s, l] = a.length <= b.length ? [a, b] : [b, a];
		return a[0] === b[0] || s.every((w) => l.includes(w));
	});
}

/** The bank payments between us, by any of their names. Newest first, as the list is. */
export function between(names: string[], txns: any[], nameOf: (t: any) => string): any[] {
	const set = new Set(names.map(low));
	return txns.filter((t) => set.has(low(nameOf(t) || '')));
}

/** Credits that can have paid these parts: theirs first, then those of the same amount, then the rest.
 *  Not money between my own accounts, and not what already paid another person's part. */
export function credits(p: Person, parts: Part[], txns: any[], nameOf: (t: any) => string, everyone: Person[] = []): any[] {
	const used = new Set(everyone.filter((o) => o.id !== p.id).flatMap((o) => o.parts.map((x) => x.credit)));
	const from = parts.map((x) => x.date).sort()[0] ?? '';
	const due = sum(parts);
	const theirs = new Set(between([p.name, ...p.also], txns, nameOf).map((t) => t.id));
	const rank = (t: any) => (theirs.has(t.id) ? 0 : 2) + (Math.abs(t.amount - due) < 1 ? 0 : 1);
	return txns
		.filter((t) => t.amount > 0 && t.date >= from && !t.transferId && !t.transferSelf && !used.has(t.id))
		.sort((a, b) => rank(a) - rank(b) || String(b.date).localeCompare(String(a.date)));
}

/** A friendly reminder to send. */
export function reminder(p: Person, money: (n: number) => string, textOf: (x: Part) => string): string {
	const parts = open(p);
	return [`Hi ${p.name.split(' ')[0]}, your part of what I paid:`, ...parts.map((x) => `• ${dayLong(x.date)}, ${textOf(x)}: ${money(x.amount)}`), `Total: ${money(sum(parts))}`].join('\n');
}

export const since = (p: Person): string => {
	const d = open(p).map((x) => x.date).sort()[0];
	return d ? day(d) : '';
};
