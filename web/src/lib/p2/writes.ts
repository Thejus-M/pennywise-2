// Pennywise 1's writes were txdb command lines (["txn-note", id, "text"]).
// Each one here becomes the matching Pennywise 2 command, so every change goes
// through Pennywise 2's command log (history and undo) like its own screens did.

/* eslint-disable @typescript-eslint/no-explicit-any */

import { command, commandWithId, p2, P2Error } from './client.ts';
import type { Views } from './snapshot.ts';
import { lookups } from './snapshot.ts';

type Any = any;

export class NotYet extends P2Error {
	constructor(what: string) {
		super(400, 'not_supported', `${what} is not available with the Pennywise 2 server yet.`);
	}
}

const minor = (rupees: string | number) => Math.round(Number(rupees) * 100);
const flag = (s: string | undefined) => s === '1' || s === 'true';
/** Value after `--name` in an argument list ('' when absent or "-"). */
function opt(args: string[], name: string): string {
	const i = args.indexOf(name);
	const v = i === -1 ? '' : (args[i + 1] ?? '');
	return v === '-' ? '' : v;
}
const positional = (args: string[]) => {
	const out: string[] = [];
	for (let i = 0; i < args.length; i++) {
		if (args[i].startsWith('--')) {
			if (args[i] !== '--only-this' && args[i] !== '--unlock' && args[i] !== '--undo') i++;
			continue;
		}
		out.push(args[i]);
	}
	return out;
};

export type WriteCtx = { views: Views; snap: Any };

function categoryId(ctx: WriteCtx, category: string, sub: string): string | null {
	if (!category) return null;
	const L = lookups(ctx.views);
	return L.catByName.get(`${category}\u0000${sub}`) ?? L.catByName.get(`${category}\u0000`) ?? null;
}

async function payeeIdOf(txnId: string): Promise<string | null> {
	const d = await p2(`/views/txns/${encodeURIComponent(txnId)}`);
	return d?.payee?.id ?? null;
}

/** The payee id behind a Pennywise 1 group key ("payee:<name>"); null for a row with no payee. */
async function payeeIdOfKey(groupKey: string): Promise<string | null> {
	if (!groupKey.startsWith('payee:')) return null;
	const name = groupKey.slice(6).toLowerCase();
	const d = await p2('/views/payees');
	return (d?.payees ?? []).find((p: Any) => String(p.name).toLowerCase() === name)?.id ?? null;
}

const txnOf = (ctx: WriteCtx, id: string) => (ctx.snap?.transactions ?? []).find((t: Any) => t.id === id);

/** The split share of `person` on payment `txnId`, from the People view. */
function shareOf(ctx: WriteCtx, txnId: string, person: string): Any {
	for (const p of ctx.views.people.people ?? [])
		if (p.name.toLowerCase() === person.toLowerCase()) for (const s of p.shares ?? []) if (s.txn_id === txnId) return s;
	return null;
}

async function refundLinkOf(txnId: string, wantState?: string): Promise<string | null> {
	const d = await p2(`/views/txns/${encodeURIComponent(txnId)}`);
	const lines = [d?.refund?.refund_of, ...(d?.refund?.refunds ?? [])].filter(Boolean);
	const hit = lines.find((l: Any) => !wantState || l.state === wantState);
	return hit?.id ?? null;
}

export async function runWrite(args: string[], ctx: WriteCtx): Promise<void> {
	const [name, ...rest] = args;
	const pos = positional(rest);
	switch (name) {
		case 'set-tracked':
			await command('txn.review', { id: pos[0], reviewed: flag(pos[1]) });
			return;
		case 'set-tracked-many':
			await command('txn.review_many', { ids: pos.slice(1), reviewed: flag(pos[0]) });
			return;
		case 'txn-note':
			await command('txn.note', { id: pos[0], note: pos[1] ?? '' });
			return;
		case 'txn-category': {
			const [id, category, sub] = pos;
			const cid = categoryId(ctx, category, sub ?? '');
			if (category && !cid) throw new P2Error(400, 'invalid', `No category called ${category}${sub ? ' › ' + sub : ''}.`);
			const onlyThis = rest.includes('--only-this');
			const t = txnOf(ctx, id);
			if (!onlyThis && t?.p2?.payee) await command('payee.teach', { txn_id: id, category_id: cid });
			await command('txn.categorise', { id, category_id: cid });
			return;
		}
		case 'rename': {
			const [groupKey, newName] = pos;
			const t = (ctx.snap?.transactions ?? []).find((x: Any) => x.groupKey === groupKey);
			const payee = t ? await payeeIdOf(t.id) : null;
			if (!payee) throw new P2Error(400, 'invalid', 'This payment has no payee to rename yet.');
			// No name: back to the bank's own text for it.
			const name = newName || String(t?.merchant ?? '').trim().slice(0, 80);
			if (!name) throw new P2Error(400, 'invalid', 'The bank gave no name for this payment.');
			await command('payee.rename', { id: payee, name });
			return;
		}
		case 'bill-paid': {
			const card = (ctx.snap?.cardOverviews ?? []).find((c: Any) => c.accountId === pos[0]);
			const sid = card?.p2?.statementId;
			if (!sid) throw new P2Error(400, 'invalid', 'This card has no bill to mark.');
			await command('card.mark_paid', { id: sid, paid: flag(pos[1]) });
			return;
		}
		case 'transfer-split': {
			const t = txnOf(ctx, pos[0]);
			const link = t?.p2?.transferLink;
			if (!link) throw new P2Error(400, 'invalid', 'This is not a transfer.');
			await command('transfer.reject', { id: link });
			return;
		}
		case 'transfers-mark-seen':
			return;
		case 'receipt-link':
			await command('bill.link', { id: pos[0], txn_id: pos[1] });
			return;
		case 'receipt-assign': {
			// One pick per bill line (1-based here, 0-based in Pennywise 2).
			const picks: Any[] = JSON.parse(pos[1] ?? '[]');
			const items = picks.map((p: Any) => {
				const cid = p.category ? categoryId(ctx, p.category, p.subcategory ?? '') : null;
				if (p.category && !cid) throw new P2Error(400, 'invalid', `No category called ${p.category}.`);
				return { line: Number(p.line) - 1, category_id: cid, people: (p.people ?? []).map(String), me: p.me !== false };
			});
			await command('bill.assign', { id: pos[0], items });
			return;
		}
		case 'receipt-plan': {
			// The payment's category, trip and note, set on the bill (before the
			// payment comes, they wait on the bill and go onto it when linked).
			const p: Any = JSON.parse(pos[1] ?? '{}');
			const cid = p.category ? categoryId(ctx, p.category, p.subcategory ?? '') : null;
			if (p.category && !cid) throw new P2Error(400, 'invalid', `No category called ${p.category}.`);
			await command('bill.plan', { id: pos[0], category_id: cid, trip_id: p.tripId ?? null, note: (p.note ?? '').trim() || null });
			return;
		}
		case 'receipt-confirm':
			await command('bill.confirm', { id: pos[0] });
			return;
		case 'receipt-save': {
			const { items, header } = JSON.parse(pos[1] ?? '{}');
			await saveBill(ctx, pos[0], items ?? [], header ?? {});
			return;
		}
		case 'receipt-unlink': {
			// A bill filed as cash or "not a bill" goes back to the ones to link.
			const b = (ctx.views.bills.bills ?? []).find((x: Any) => x.id === pos[0]);
			if (b?.filed_as) await command('bill.file', { id: pos[0], as: null });
			else await command('bill.unlink', { id: pos[0] });
			return;
		}
		case 'receipt-remove':
			await command('bill.remove', { id: pos[0] });
			return;
		case 'txn-split': {
			const id = pos[0];
			const shares = pos
				.slice(1)
				.filter((p) => p.includes('='))
				.map((p) => {
					const at = p.lastIndexOf('=');
					return { name: p.slice(0, at), amount_minor: minor(p.slice(at + 1)) };
				});
			const detail = opt(rest, '--detail');
			await command('split.set', { txn_id: id, shares, detail: detail ? JSON.parse(detail) : null });
			return;
		}
		case 'txn-unsplit': {
			// Pennywise 2 keeps a split whose shares were paid back; Pennywise 1 dropped it all at once.
			for (const p of ctx.views.people.people ?? [])
				for (const s of p.shares ?? []) if (s.txn_id === pos[0] && s.settled_at) await command('split.unsettle', { id: s.id });
			await command('split.remove', { txn_id: pos[0] });
			return;
		}
		case 'split-settle':
		case 'split-unsettle': {
			const s = shareOf(ctx, pos[0], pos[1]);
			if (!s) throw new P2Error(400, 'invalid', `${pos[1]} has no share in this payment.`);
			if (name === 'split-settle') await command('split.settle', pos[2] ? { id: s.id, txn_id: pos[2] } : { id: s.id });
			else await command('split.unsettle', { id: s.id });
			return;
		}
		case 'person-add':
			await command('person.add', { name: pos[0] });
			return;
		case 'person-rename': {
			const p = (ctx.views.people.people ?? []).find((x: Any) => x.name === pos[0]);
			if (!p) throw new P2Error(400, 'invalid', `No person called ${pos[0]}.`);
			await command('person.rename', { id: p.id, name: pos[1] });
			return;
		}
		case 'group-save':
		case 'group-delete': {
			const groups: Any[] = (ctx.snap?.groups ?? []).filter((g: Any) => g.name.toLowerCase() !== pos[0].toLowerCase());
			if (name === 'group-save') groups.push({ name: pos[0], members: pos.slice(1) });
			await command('setting.set', { key: 'split.groups', value: groups });
			return;
		}
		case 'trip-create':
		case 'trip-edit': {
			const [a, b, c, d] = pos;
			const f = name === 'trip-create' ? { name: a, start_on: b, end_on: c } : { name: b, start_on: c, end_on: d };
			const place = opt(rest, '--place');
			const budget = opt(rest, '--budget');
			const fields = { ...f, place: place || null, budget_minor: budget ? minor(budget) : null };
			if (name === 'trip-create') await command('trip.add', fields);
			else await command('trip.update', { id: a, ...fields });
			return;
		}
		case 'trip-delete': {
			// Pennywise 2 removes a trip only once no payment is added to or taken out of it by hand.
			const trip = (ctx.views.trips.trips ?? []).find((t: Any) => t.id === pos[0]);
			for (const x of trip?.txns ?? []) if (x.how !== 'date') await command('trip.member', { trip_id: pos[0], txn_id: x.id, mode: 'auto' });
			await command('trip.remove', { id: pos[0] });
			return;
		}
		case 'trip-add':
		case 'trip-remove':
			await command('trip.member', { trip_id: pos[0], txn_id: pos[1], mode: name === 'trip-add' ? 'add' : 'remove' });
			return;
		case 'trip-never': {
			const cid = categoryId(ctx, pos[0], '');
			if (!cid) throw new P2Error(400, 'invalid', `No category called ${pos[0]}.`);
			await command('trip.never', { category_id: cid, never: flag(pos[1]) });
			return;
		}
		case 'refund-link':
			if (!pos[1]) throw new NotYet('A refund with no purchase');
			await command('refund.link', { refund_txn_id: pos[0], purchase_txn_id: pos[1] });
			return;
		case 'refund-unlink':
		case 'refund-not': {
			const link = await refundLinkOf(pos[0]);
			if (!link) throw new P2Error(400, 'invalid', 'This payment has no refund link.');
			await command('refund.reject', { id: link });
			return;
		}
		case 'refund-expect':
			await command('refund.expect', { purchase_txn_id: pos[0] });
			return;
		case 'refund-unexpect': {
			const link = await refundLinkOf(pos[0], 'pending');
			if (link) await command('refund.reject', { id: link });
			return;
		}
		case 'refund-verify':
			await command('refund.scan', {});
			return;
		case 'dupe-ok':
			await command('txn.not_duplicate', { id: pos[0] });
			if (pos[1]) await command('txn.not_duplicate', { id: pos[1] }).catch(() => null);
			return;
		case 'dupe-remove':
			await command('txn.hide_duplicate', { id: pos[0] });
			return;
		case 'account-lock': {
			const id = pos[0];
			if (rest.includes('--unlock')) {
				await command('account.unlock', { account_id: id });
				return;
			}
			const a = (ctx.views.accounts.accounts ?? []).find((x: Any) => x.id === id);
			if (!a?.last_txn_on) throw new P2Error(400, 'invalid', 'This account has no payments to lock yet.');
			await command('account.reconcile', { account_id: id, up_to: a.last_txn_on, balance_minor: a.balance_minor });
			return;
		}
		case 'merchant-merge': {
			// Pennywise 2 merges payees; the merge is undone with its own command id.
			const undos: Record<string, string> = { ...(ctx.views.settings.settings?.['payee.merge_undo'] ?? {}) };
			if (rest[0] === '--undo') {
				const target = undos[pos[0]];
				if (!target) throw new P2Error(400, 'invalid', 'This merge was made somewhere else: undo it from the history.');
				await command('undo', { target });
				delete undos[pos[0]];
				await command('setting.set', { key: 'payee.merge_undo', value: undos });
				return;
			}
			const [from, into] = [await payeeIdOfKey(pos[0]), await payeeIdOfKey(pos[1])];
			if (!from || !into) throw new P2Error(400, 'invalid', 'Only payees the bank names can be merged; this payment has none.');
			const done = await commandWithId('payee.merge', { from_id: from, into_id: into });
			undos[pos[0]] = done;
			await command('setting.set', { key: 'payee.merge_undo', value: undos });
			return;
		}
		case 'receipt-cash':
		case 'receipt-ignore':
			await command('bill.file', { id: pos[0], as: name === 'receipt-cash' ? 'cash' : 'ignored' });
			return;
		case 'receipt-unfile':
			await command('bill.file', { id: pos[0], as: null });
			return;
		case 'note-bill':
			throw new NotYet('Typing a bill as lines');
		case 'trip-budget': {
			// Budgets per trip category: one setting, { tripId: { category: rupees } }.
			const all: Record<string, Record<string, number>> = structuredClone(ctx.views.settings.settings?.['trip.category_budgets'] ?? {});
			const [tid, cat, amount] = pos;
			const mine = { ...(all[tid] ?? {}) };
			if (amount && amount !== '-') mine[cat] = Number(amount);
			else delete mine[cat];
			if (Object.keys(mine).length) all[tid] = mine;
			else delete all[tid];
			// Trips that are gone drop out.
			const live = new Set((ctx.views.trips.trips ?? []).map((t: Any) => t.id));
			for (const k of Object.keys(all)) if (!live.has(k) && k !== tid) delete all[k];
			await command('setting.set', { key: 'trip.category_budgets', value: all });
			return;
		}
		case 'refund-restore':
			await command('refund.restore', { id: pos[0] });
			return;
		case 'transfer-restore':
		case 'refund-mode':
			// refund-mode is how a refund goes to Cashew: it comes with the Cashew import.
			throw new NotYet('This refund or transfer option');
		case 'goods-set-category':
		case 'goods-merge': {
			// Items group by name; the server reads these two settings when it groups them.
			const key = name === 'goods-merge' ? 'goods.merge' : 'goods.category';
			const map: Record<string, string> = { ...(ctx.views.settings.settings?.[key] ?? {}) };
			const [item, value] = pos;
			if (value) map[item] = value;
			else delete map[item];
			await command('setting.set', { key, value: map });
			return;
		}
		case 'cashew-unsynced':
		case 'cashew-verify':
			throw new NotYet('Cashew sync');
		default:
			throw new NotYet(`The "${name}" change`);
	}
}

/** Saves a bill edited by hand: header and items, each item keeping what the reader found
 *  for it (its category, MRP) unless the edit changed it. */
export async function saveBill(ctx: WriteCtx, id: string, items: Any[], header: Any): Promise<void> {
	const bill = (ctx.views.bills.bills ?? []).find((b: Any) => b.id === id);
	const old: Any[] = bill?.details?.items ?? [];
	const total = Number(header?.total);
	await command('bill.edit', {
		id,
		merchant: header?.merchant ?? undefined,
		date: header?.date || undefined,
		total: Number.isFinite(total) && total > 0 ? total : undefined,
		details: {
			...(bill?.state === 'read' ? {} : { manual: true }),
			items: items.map((x: Any) => {
				const was = x.line != null && x.line >= 1 && x.line <= old.length ? old[x.line - 1] : {};
				const out: Any = { ...was, description: x.description ?? x.name ?? '' };
				if (x.amount != null && Number.isFinite(Number(x.amount))) out.amount = Number(x.amount);
				else delete out.amount;
				if (x.qty != null && Number.isFinite(Number(x.qty))) out.qty = Number(x.qty);
				else delete out.qty;
				return out;
			})
		}
	});
}
