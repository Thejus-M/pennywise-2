// Pennywise 1's writes were txdb command lines (["txn-note", id, "text"]).
// Each one here becomes the matching Pennywise 2 command, so every change goes
// through Pennywise 2's command log (history and undo) like its own screens did.

/* eslint-disable @typescript-eslint/no-explicit-any */

import { command, commandResult, commandDone, commandWithId, p2, P2Error } from './client.ts';
import { failedParts, type Views } from './snapshot.ts';
import { lookups } from './snapshot.ts';
import { billPatch } from '../receipts/bill-patch.ts';

type Any = any;

export class NotYet extends P2Error {
	constructor(what: string) {
		super(400, 'not_supported', `${what} is not available with the Pennywise 2 server yet.`);
	}
}

const splitFirst = () => new P2Error(400, 'invalid', 'This bill is split. Remove the split first, then the item.');
const minor = (rupees: string | number) => Math.round(Number(rupees) * 100);
const flag = (s: string | undefined) => s === '1' || s === 'true';
/** Value after `--name` in an argument list ('' when absent or "-"). */
function opt(args: string[], name: string): string {
	const i = args.indexOf(name);
	const v = i === -1 ? '' : (args[i + 1] ?? '');
	return v === '-' ? '' : v;
}
const FLAGS = new Set(['--only-this', '--unlock', '--undo']);
const VALUED = new Set(['--detail', '--place', '--budget']);
const positional = (args: string[]) => {
	const out: string[] = [];
	for (let i = 0; i < args.length; i++) {
		// Only our own options: a note or a name may start with two dashes.
		if (FLAGS.has(args[i]) || VALUED.has(args[i])) {
			if (VALUED.has(args[i])) i++;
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

/** Runs one write. Returns the command's id where the screen offers Undo (see 'undo'). */
export async function runWrite(args: string[], ctx: WriteCtx): Promise<string | { cmd: string; payments?: number; cmds?: string[] } | void> {
	const [name, ...rest] = args;
	const pos = positional(rest);
	switch (name) {
		case 'set-tracked':
			return commandWithId('txn.review', { id: pos[0], reviewed: flag(pos[1]) });
		case 'set-tracked-many':
			return commandWithId('txn.review_many', { ids: pos.slice(1), reviewed: flag(pos[0]) });
		case 'txn-note':
			return commandWithId('txn.note', { id: pos[0], note: pos[1] ?? '' });
		case 'txn-category': {
			const [id, category, sub] = pos;
			const cid = categoryId(ctx, category, sub ?? '');
			if (category && !cid) throw new P2Error(400, 'invalid', `No category called ${category}${sub ? ' › ' + sub : ''}.`);
			// One command for "all from this payee": one Undo brings every payment back.
			if (!rest.includes('--only-this') && txnOf(ctx, id)?.p2?.payee) return commandDone('payee.teach', { txn_id: id, category_id: cid });
			return commandDone('txn.categorise', { id, category_id: cid });
		}
		case 'txn-category-many': {
			const [category, sub, ...ids] = args.slice(1);
			const cid = categoryId(ctx, category, sub);
			if (category && !cid) throw new P2Error(400, 'invalid', `No category called ${category}${sub ? ' › ' + sub : ''}.`);
			return commandWithId('txn.categorise_many', { ids, category_id: cid });
		}
		case 'rename': {
			// The payment, not the group key: the key has the old name in it.
			const [id, newName] = pos;
			const t = txnOf(ctx, id);
			const payee = t ? await payeeIdOf(t.id) : null;
			if (!payee) throw new P2Error(400, 'invalid', 'This payment has no payee to rename yet.');
			// No name: back to the bank's own text for it.
			const name = newName || String(t?.merchant ?? '').trim().slice(0, 80);
			if (!name) throw new P2Error(400, 'invalid', 'The bank gave no name for this payment.');
			return commandWithId('payee.rename', { id: payee, name });
		}
		case 'bill-paid': {
			const card = (ctx.snap?.cardOverviews ?? []).find((c: Any) => c.accountId === pos[0]);
			const sid = card?.p2?.statementId;
			if (!sid) throw new P2Error(400, 'invalid', 'This card has no bill to mark.');
			await command('card.mark_paid', { id: sid, paid: flag(pos[1]) });
			return;
		}
		case 'card-days': {
			const day = (s: string) => (s && s !== '-' ? Number(s) : null);
			await command('card.set_days', { account_id: pos[0], statement_day: day(pos[1]), due_day: day(pos[2]) });
			return;
		}
		case 'card-limit': {
			const rupees = Number(pos[1]) || 0;
			await command('card.set_limit', { account_id: pos[0], limit_minor: rupees > 0 ? Math.round(rupees * 100) : null });
			return;
		}
		case 'card-share': {
			// pos[0]: '1' for one limit, '0' for a limit of its own; then the cards.
			const all: Record<string, string> = { ...(ctx.views.settings.settings?.['card.one_limit'] ?? {}) };
			const [one, ...ids] = pos;
			for (const id of ids) all[id] = one === '1' ? ids[0] : '';
			return commandWithId('setting.set', { key: 'card.one_limit', value: all });
		}
		case 'own-transfer': {
			// "Between my accounts": a hidden kind, so it is found by its key, not by its name.
			const own = (ctx.views.categories.categories ?? []).find((c: Any) => c.key === 'transfer.own');
			if (!own) throw new P2Error(500, 'failed', 'The transfer kind is missing.');
			return (await commandDone('txn.categorise', { id: pos[0], category_id: own.id })).cmd;
		}
		case 'card-bill':
			// The payment paid the bill of a card; pos[1] is the card, when the user knows it.
			return (await commandDone('transfer.link', { out_txn_id: pos[0], kind: 'card_bill', card_id: pos[1] ?? '' })).cmd;
		case 'transfer-split': {
			const t = txnOf(ctx, pos[0]);
			const link = t?.p2?.transferLink;
			if (!link) throw new P2Error(400, 'invalid', 'This is not a transfer.');
			await command('transfer.reject', { id: link });
			return;
		}
		case 'transfers-mark-seen':
			return;
		case 'undo':
			await command('undo', { target: pos[0] });
			return;
		case 'receipt-patch': {
			// One hand edit of a bill (receipts/bill-patch.ts): only what changed.
			const patch: Any = JSON.parse(pos[1] ?? '{}');
			const bill = (ctx.views.bills.bills ?? []).find((b: Any) => b.id === pos[0]);
			const fewer = (patch.details?.items?.length ?? Infinity) < (bill?.details?.items?.length ?? 0);
			const txnId = typeof bill?.txn === 'string' ? bill.txn : bill?.txn?.id;
			// The split is stored by item number: removing an item under it would move people to other items.
			if (fewer && bill?.link_state === 'linked' && txnOf(ctx, txnId)?.split) throw splitFirst();
			if (bill && bill.state !== 'read') patch.details = { ...(patch.details ?? {}), manual: true };
			return commandWithId('bill.edit', { id: pos[0], ...patch });
		}
		case 'receipt-link':
			return commandWithId('bill.link', { id: pos[0], txn_id: pos[1] });
		case 'receipt-assign': {
			// One pick per bill line (1-based here, 0-based in Pennywise 2).
			const picks: Any[] = JSON.parse(pos[1] ?? '[]');
			const items = picks.map((p: Any) => {
				const cid = p.category ? categoryId(ctx, p.category, p.subcategory ?? '') : null;
				if (p.category && !cid) throw new P2Error(400, 'invalid', `No category called ${p.category}.`);
				return { line: Number(p.line) - 1, category_id: cid, people: (p.people ?? []).map(String), me: p.me !== false, ...(p.mode && p.mode !== 'even' ? { mode: p.mode, values: p.values ?? {} } : {}) };
			});
			const whole = JSON.parse(pos[2] ?? 'null');
			return commandWithId('bill.assign', { id: pos[0], items, ...(whole ? { whole } : {}), ...(pos[3] === 'equal' ? { extras: 'equal' } : {}) });
		}
		case 'receipt-plan': {
			// The payment's category, trip and note, set on the bill (before the
			// payment comes, they wait on the bill and go onto it when linked).
			const p: Any = JSON.parse(pos[1] ?? '{}');
			const cid = p.category ? categoryId(ctx, p.category, p.subcategory ?? '') : null;
			if (p.category && !cid) throw new P2Error(400, 'invalid', `No category called ${p.category}.`);
			return commandWithId('bill.plan', { id: pos[0], category_id: cid, trip_id: p.tripId ?? null, note: (p.note ?? '').trim() || null });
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
			if (b?.filed_as) return commandWithId('bill.file', { id: pos[0], as: null });
			return commandWithId('bill.unlink', { id: pos[0] });
		}
		case 'receipt-keep-one':
			return commandWithId('bill.keep_one', { id: pos[0], drop: pos[1] });
		case 'receipt-remove':
			return commandWithId('bill.remove', { id: pos[0] });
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
			return commandDone('split.set', { txn_id: id, shares, detail: detail ? JSON.parse(detail) : null });
		}
		case 'split-categories': {
			const items = JSON.parse(pos[2] ?? '[]').map((p: Any) => {
				const cid = p.category ? categoryId(ctx, p.category, p.subcategory ?? '') : null;
				if (p.category && !cid) throw new P2Error(400, 'invalid', `No category called ${p.category}.`);
				return { line: Number(p.line) - 1, category_id: cid, mine_minor: Math.round(Number(p.mine) * 100) || 0, people: p.people ?? [], me: p.me !== false };
			});
			return commandDone('split.category', { txn_id: pos[0], bill_id: pos[1], items });
		}
		case 'txn-unsplit': {
			// Pennywise 2 keeps a split whose shares were paid back; Pennywise 1 dropped it all at once.
			for (const p of ctx.views.people.people ?? [])
				for (const s of p.shares ?? []) if (s.txn_id === pos[0] && s.settled_at) await command('split.unsettle', { id: s.id });
			return commandDone('split.remove', { txn_id: pos[0] });
		}
		case 'split-settle':
		case 'split-unsettle': {
			const s = shareOf(ctx, pos[0], pos[1]);
			if (!s) throw new P2Error(400, 'invalid', `${pos[1]} has no share in this payment.`);
			if (name === 'split-settle') return commandDone('split.settle', pos[2] ? { id: s.id, txn_id: pos[2] } : { id: s.id });
			return commandDone('split.unsettle', { id: s.id });
		}
		case 'parts-settle':
			return commandDone('split.settle_many', { ids: pos.slice(1), txn_id: pos[0] || null });
		case 'part-unsettle':
			return commandDone('split.unsettle', { id: pos[0] });
		case 'person-merge':
			return commandDone('person.merge', { from_id: pos[0], into_id: pos[1] });
		case 'person-name-add':
			return commandDone('person.name_add', { id: pos[0], name: pos[1] });
		case 'person-name-remove':
			return commandDone('person.name_remove', { id: pos[0], name: pos[1] });
		case 'person-add':
			await command('person.add', { name: pos[0] });
			return;
		case 'person-rename': {
			return commandDone('person.rename', { id: pos[0], name: pos[1] });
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
		case 'vehicle-tag':
			return commandWithId('vehicle.tag', { vehicle_id: pos[0] || null, txn_ids: pos.slice(1) });
		case 'transfer-lite':
			return commandDone('transfer.set_kind', { id: pos[0], kind: 'upi_lite' });
		case 'vehicle-remove':
			return commandWithId('vehicle.remove', { id: pos[0] });
		case 'recurring-save': {
			const { id, txn, f } = JSON.parse(rest[0]);
			if (txn) f.payee_id = await payeeIdOf(txn);
			if (txn && !f.payee_id) throw new P2Error(400, 'invalid', 'This payment has no payee to follow.');
			return id ? commandWithId('recurring.update', { id, ...f }) : commandWithId('recurring.add', f);
		}
		case 'recurring-end':
			return commandWithId('recurring.end', { id: pos[0], ended_on: pos[1] || null });
		case 'recurring-remove':
			return commandWithId('recurring.remove', { id: pos[0] });
		case 'recurring-dismiss':
			return commandWithId('recurring.dismiss', { payee_id: pos[0] });
		case 'recurring-pick': {
			// pos: series id, the payment it is ('' for none of them), then every payment that was asked about.
			const [id, yes, ...asked] = pos;
			const all: Record<string, { yes?: string[]; no?: string[] }> = structuredClone(ctx.views.settings.settings?.['recurring.picks'] ?? {});
			const p = (all[id] ??= {});
			// The newest few only: the setting stays small.
			p.yes = [...new Set([...(p.yes ?? []), ...(yes ? [yes] : [])])].slice(-60);
			p.no = [...new Set([...(p.no ?? []), ...asked.filter((x) => x !== yes)])].slice(-60);
			return commandWithId('setting.set', { key: 'recurring.picks', value: all });
		}
		case 'trip-recurring':
			await command('setting.set', { key: 'trip.count_recurring', value: flag(pos[0]) });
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
		case 'refund-yes': {
			const link = await refundLinkOf(pos[0], 'suggested');
			if (link) return commandWithId('refund.confirm', { id: link });
			return;
		}
		case 'fuel-returns':
			return commandWithId('refund.fuel', {});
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
			return commandWithId('txn.hide_duplicate', pos[1] ? { id: pos[0], of: pos[1] } : { id: pos[0] });
		case 'account-lock': {
			const id = pos[0];
			if (rest.includes('--unlock')) {
				await command('account.unlock', { account_id: id });
				return;
			}
			const a = (ctx.views.accounts.accounts ?? []).find((x: Any) => x.id === id);
			if (!a?.last_txn_on) throw new P2Error(400, 'invalid', 'This account has no payments to lock yet.');
			// The bank's own balance, never ours: only then does the server's check mean something.
			if (a.reading_minor == null || !a.reading_on)
				throw new P2Error(400, 'invalid', 'The bank has not shown a balance for this account yet, so there is nothing to check it against. Fetch it first.');
			await command('account.reconcile', { account_id: id, up_to: a.reading_on, balance_minor: a.reading_minor });
			return;
		}
		case 'card-accept-bank':
			await command('card.accept_bank', { account_id: pos[0] });
			return;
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
			return done;
		}
		case 'receipt-cash':
		case 'receipt-ignore':
			return commandWithId('bill.file', { id: pos[0], as: name === 'receipt-cash' ? 'cash' : 'ignored' });
		case 'bill-join':
			return commandWithId('bill.join', { id: pos[0], page_id: pos[1], same: pos[2] ? JSON.parse(pos[2]) : [] });
		case 'bill-kind':
			return commandWithId('bill.kind', { id: pos[0], kind: pos[1] });
		case 'bill-separate':
			return commandWithId('bill.separate', { id: pos[0] });
		case 'bill-not-same':
			return commandWithId('bill.not_same', { a_id: pos[0], b_id: pos[1] });
		case 'ai-accept':
			return commandWithId('guess.accept', { ids: pos });
		case 'category-new': {
			// The user's own new category from the picker: under a listed one, or at the top. Undo takes it away.
			const [name, parentName, icon, dir] = pos;
			const parent = parentName ? categoryId(ctx, parentName, '') : null;
			if (parentName && !parent) throw new P2Error(400, 'invalid', `No category called ${parentName}.`);
			const made = await commandResult('category.create', { name, ...(parent ? { parent_id: parent } : { direction: dir === 'income' ? 'income' : 'expense' }), ...(icon ? { icon } : {}) });
			return { cmd: made.cmd, cmds: [made.cmd] };
		}
		case 'ai-new-category': {
			// The model's new name, always with a subcategory: under a listed category, or under a new top
			// category made first. Then the payment gets it. Every step comes back with its id, for one undo.
			const [id, category, subName, icon, dir, topIcon] = pos;
			const cmds: string[] = [];
			const make = async (args: Any) => {
				const made = await commandResult('category.create', args);
				const cid = made?.result?.id;
				if (!cid) throw new P2Error(500, 'failed', 'The category was not made.');
				cmds.push(made.cmd);
				return cid as string;
			};
			try {
				// Exact names only: categoryId falls back to the parent, which would file it one level too high.
				const exact = (c: string, sub: string) => lookups(ctx.views).catByName.get(`${c}\u0000${sub}`) ?? null;
				let target = exact(category, subName || '');
				if (!target) {
					let parent = exact(category, '');
					if (!parent) parent = await make({ name: category, direction: dir === 'income' ? 'income' : 'expense', ...((subName ? topIcon : icon) ? { icon: subName ? topIcon : icon } : {}) });
					target = subName ? await make({ name: subName, parent_id: parent, ...(icon ? { icon } : {}) }) : parent;
				}
				const done = await commandDone('txn.categorise', { id, category_id: target });
				cmds.push(done.cmd);
				return { cmd: done.cmd, cmds };
			} catch (e) {
				// No half-made category stays behind.
				for (const c of [...cmds].reverse()) await command('undo', { target: c }).catch(() => undefined);
				throw e;
			}
		}
		case 'category-remove': {
			// [category, subcategory or '', where its payments go: category, subcategory] by exact names.
			const exact = (c: string, sub: string) => (c ? (lookups(ctx.views).catByName.get(`${c}\u0000${sub}`) ?? null) : null);
			const [cat, sub, toCat, toSub] = pos;
			const id = exact(cat, sub || '');
			if (!id) throw new P2Error(400, 'invalid', 'That category is not there any more.');
			const to = toCat ? exact(toCat, toSub || '') : null;
			if (toCat && !to) throw new P2Error(400, 'invalid', `No category called ${toCat}.`);
			return (await commandDone('category.remove', { id, ...(to ? { move_to: to } : {}) })).cmd;
		}
		case 'category-rename': {
			const id = lookups(ctx.views).catByName.get(`${pos[0]}\u0000${pos[1] || ''}`);
			if (!id) throw new P2Error(400, 'invalid', 'That category is not there any more.');
			return (await commandDone('category.update', { id, name: pos[2] })).cmd;
		}
		case 'ai-seen':
			await command('setting.set', { key: 'ui.ai_seen', value: pos[0] ?? '' });
			return;
		case 'delivery-set':
			return commandWithId('delivery.set', { [pos[0] === 'txn' ? 'txn_id' : 'bill_id']: pos[1], action: pos[2], ...(pos[3] ? { due_on: pos[3] } : {}) });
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
			if (!failedParts.includes('trips')) for (const k of Object.keys(all)) if (!live.has(k) && k !== tid) delete all[k];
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
			// '' as a category means "none", said by the user; as a join it takes the join away.
			if (value || name === 'goods-set-category') map[item] = value ?? '';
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
	const details: Any = bill?.details ?? {};
	const old: Any[] = details.items ?? [];
	const total = Number(header?.total);
	const stored = (x: Any) => x.line != null && x.line >= 1 && x.line <= old.length;
	const kept = new Set(items.filter(stored).map((x: Any) => Number(x.line)));
	const gone = old.map((_, i) => i + 1).filter((l) => !kept.has(l)).reverse();
	const txnId = typeof bill?.txn === 'string' ? bill.txn : bill?.txn?.id;
	if (gone.length && bill?.link_state === 'linked' && txnOf(ctx, txnId)?.split) throw splitFirst();
	// Removing a line moves what is stored by line number (who had it, its photo) with the rest.
	const cut = gone.length ? billPatch(details, { merchant: '', date: '', total: null }, gone.map((line) => ({ op: 'item-remove' as const, line })), (k) => !!bill?.items?.[k]?.photo) : null;
	const left: Any[] = cut?.details?.items ?? old;
	const at = new Map([...kept].sort((a, b) => a - b).map((l, i) => [l, i]));
	const saved = (x: Any) => {
		const was: Any = stored(x) ? left[at.get(Number(x.line))!] : {};
		const out: Any = { ...was, description: x.description ?? x.name ?? '' };
		if (x.amount != null && Number.isFinite(Number(x.amount))) out.amount = Number(x.amount);
		else delete out.amount;
		if (x.qty != null && Number.isFinite(Number(x.qty))) out.qty = Number(x.qty);
		else delete out.qty;
		// The stored rate follows an amount or quantity typed here, so the line agrees with itself.
		if (was.rate != null && out.amount != null && (out.amount !== was.amount || out.qty !== was.qty)) out.rate = Math.round((out.amount / (out.qty || 1)) * 100) / 100;
		return out;
	};
	await command('bill.edit', {
		id,
		merchant: header?.merchant ?? undefined,
		date: header?.date || undefined,
		total: Number.isFinite(total) && total > 0 ? total : undefined,
		details: {
			...(bill?.state === 'read' ? {} : { manual: true }),
			...(cut?.details?.assign ? { assign: cut.details.assign } : {}),
			items: [...items.filter(stored).sort((a: Any, b: Any) => a.line - b.line), ...items.filter((x: Any) => !stored(x))].map(saved)
		}
	});
}
