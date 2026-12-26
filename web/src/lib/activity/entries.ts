// The lines of Activity: an icon for each kind of change, and runs of the same automatic change in one line.
import type { IconName } from '#lib/ui/Icon.svelte';

export type Change = { /** The item of a bill it is about. */ item?: string | null; label: string; from: string | null; to: string | null; text: string | null };
export type Item = { txn_id: string; name: string; amount: string; date: string; account: string; changes: Change[] };
export type Entry = {
	cmd_id: string; seq: number; at: string; name: string; title: string; items: Item[]; more: number; /** Payments it touched in all. */ total?: number;
	undone: boolean; undone_at: string | null; is_undo: boolean; can_undo: boolean; changed_later: boolean; source: string;
};

const ICONS: Record<string, IconName> = {
	undo: 'undo', 'import.commit': 'bank', 'import.resolve': 'check', 'import.resolve_new': 'plus', 'guess.accept': 'sparkle',
	'txn.categorise': 'tag', 'txn.categorise_many': 'tag', 'txn.note': 'note', 'txn.review': 'checkcircle', 'txn.review_many': 'checkcircle',
	'txn.void': 'trash', 'txn.restore': 'undo', 'txn.create': 'plus', 'txn.update': 'pencil', 'txn.merge_copies': 'copy', 'txn.hide_duplicate': 'copy', 'txn.not_duplicate': 'copy',
	'split.category': 'tag', 'split.settle': 'cash', 'split.settle_many': 'cash', 'split.unsettle': 'cash',
	'bill.link': 'link', 'bill.confirm': 'link', 'bill.relink': 'link', 'bill.link_scan': 'link', 'transfer.card_scan': 'card', 'bill.unlink': 'unlink', 'bill.remove': 'trash', 'bill.keep_one': 'receipt', 'bill.join': 'join', 'bill.assign': 'users', 'bill.plan': 'users',
	'bill.categories': 'tag', 'bill.item_photos': 'crop', 'bill.add': 'camera', 'bill.drop_copies': 'copy', 'bill.edit': 'pencil',
	'account.reconcile': 'check', 'account.unlock': 'lock', 'payee.set_category': 'tag', 'payee.teach': 'tag', 'vehicle.picture': 'image'
};
/** Every other command by its first word. */
const FAMILY: Record<string, IconName> = {
	setting: 'pencil', account: 'bank', bank: 'bank', import: 'bank', txn: 'pencil', alloc: 'layers', split: 'users', person: 'users', bill: 'receipt', delivery: 'truck',
	transfer: 'swap', refund: 'undo', payee: 'store', category: 'tag', rule: 'rule', trip: 'plane', vehicle: 'car', card: 'card', envelope: 'calculator',
	goal: 'checkcircle', holding: 'layers', recurring: 'repeat', guess: 'sparkle'
};
/** Undefined: a new kind of change with no icon yet (a test keeps that from shipping). */
export const iconFor = (name: string): IconName | undefined => ICONS[name] ?? FAMILY[name.split('.')[0]];

/** "Groceries › Vegetables" as the category and its subcategory. */
export function categoryOf(words: string): { category: string; sub: string } {
	if (words === 'No category') return { category: '', sub: '' };
	const [category, ...rest] = words.split(' › ');
	return { category, sub: rest.join(' › ') };
}

/** One line of the page: one change, or a run of the same automatic one. */
export type Line = { key: string; e: Entry; run: Entry[]; items: Item[]; count: number; title: string };

const NEW = /^(\d+) new payments? from (.+)$/;
function titleOf(run: Entry[], count: number): string {
	const news = run.map((e) => NEW.exec(e.title));
	if (news.every(Boolean)) {
		const from = [...new Set(news.map((m) => m![2]))];
		const n = news.reduce((s, m) => s + Number(m![1]), 0);
		return `${n} new ${n === 1 ? 'payment' : 'payments'}${from.length === 1 ? ` from ${from[0]}` : ''}`;
	}
	return run.length === 1 ? run[0].title : `${run[0].title} · ${Math.max(count, run.length)}`;
}
/** Your own changes, and what was taken back, keep a line each: each has its own Undo. */
const folds = (a: Entry, b: Entry) => a.name === b.name && a.source === b.source && a.source !== 'You' && !a.is_undo && !b.is_undo && a.undone === b.undone && NEW.test(a.title) === NEW.test(b.title);

export function linesOf(entries: Entry[]): Line[] {
	const runs: Entry[][] = [];
	for (const e of entries) {
		const last = runs.at(-1);
		if (last && folds(last[0], e)) last.push(e);
		else runs.push([e]);
	}
	return runs.map((run) => {
		const items = run.flatMap((e) => e.items);
		const count = items.length + run.reduce((s, e) => s + e.more, 0);
		// The oldest one names the run: it stays the same line when a newer change joins it.
		return { key: run.at(-1)!.cmd_id, e: run[0], run, items, count, title: titleOf(run, count) };
	});
}

/** Can be taken back from its line. */
export const canUndo = (e: Entry): boolean => e.can_undo && !e.changed_later;

/** A run keeps the key it had, also when a newer change or an older page joins it: an open line stays open. */
export function keepKeys(lines: Line[], was: Map<string, string>): Line[] {
	const used = new Set<string>();
	return lines.map((l) => {
		const ids = l.run.map((e) => e.cmd_id);
		const key = [...ids.map((i) => was.get(i)), l.key, ...ids, l.key + '+'].find((k): k is string => !!k && !used.has(k))!;
		used.add(key);
		for (const i of ids) was.set(i, key);
		return { ...l, key };
	});
}

/** What changed, for the one short line of a closed row: the most telling change, and how many more. */
export function gistOf(changes: Change[]): { c: Change; more: number } | null {
	const said = changes.filter((c) => c.label !== 'Review');
	const list = said.length ? said : changes;
	return list.length ? { c: list[0], more: list.length - 1 } : null;
}

/** The elements of a bill by the item they belong to; what is about the whole payment comes first. */
export function byItem(changes: Change[]): { item: string; changes: Change[] }[] {
	const out: { item: string; changes: Change[] }[] = [];
	for (const c of changes) {
		const item = c.item ?? '';
		const g = out.find((x) => x.item === item);
		if (g) g.changes.push(c);
		else out.push({ item, changes: [c] });
	}
	return out.sort((a, b) => Number(!!a.item) - Number(!!b.item));
}
