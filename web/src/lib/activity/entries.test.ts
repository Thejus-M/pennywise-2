import { readFileSync } from 'node:fs';
import { expect, test } from 'vitest';
import { categoryOf, iconFor, byItem, keepKeys, linesOf, type Entry } from './entries.ts';
import { factsOf, gistOf, iconOf } from './facts.ts';

const e = (o: Partial<Entry>): Entry => ({ cmd_id: Math.random().toString(), seq: 1, at: '2026-12-24T10:00:00Z', name: 'txn.note', title: 'Edited a note', items: [], more: 0, undone: false, undone_at: null, is_undo: false, can_undo: true, changed_later: false, source: 'You', ...o });
const it = (name: string) => ({ txn_id: name, name, amount: '-₹1.00', date: '2026-12-24', account: '', changes: [] });

test('every command that the vault knows has an icon', () => {
	const src = readFileSync('../crates/store/src/cmd.rs', 'utf8');
	const names = [...src.matchAll(/#\[serde\(rename = "([a-z_.]+)"\)\]/g)].map((m) => m[1]);
	expect(names.length).toBeGreaterThan(80);
	expect(names.filter((n) => !iconFor(n))).toEqual([]);
	expect(iconFor('import.commit')).toBe('bank');
});
test('the same automatic change in a row is one line; your own changes stay single', () => {
	const read = (n: number, who: string, items: string[], more = 0) => e({ cmd_id: 'c' + items[0], name: 'import.commit', source: 'Fetch', title: `${n} new payment${n === 1 ? '' : 's'} from ${who}`, items: items.map(it), more });
	const lines = linesOf([e({ items: [it('A')] }), e({ items: [it('B')] }), read(1, 'SBI', ['C']), read(6, 'SBI', ['D', 'E', 'F', 'G'], 2), e({ name: 'bill.read', source: 'Bill reader', title: 'Read a bill photo', items: [it('H')] }), e({ name: 'bill.read', source: 'Bill reader', title: 'Read a bill photo', items: [it('I')] })]);
	expect(lines.map((l) => [l.title, l.count])).toEqual([['Edited a note', 1], ['Edited a note', 1], ['7 new payments from SBI', 7], ['Read a bill photo · 2', 2]]);
	// The key is the oldest change: a newer one that joins does not make a new line.
	expect(lines[2].key).toBe('cD');
	expect(linesOf([read(1, 'SBI', ['C']), read(1, 'Axis', ['D'])])[0].title).toBe('2 new payments');
});
test('an undo and what was taken back never fold', () => {
	const a = { name: 'transfer.scan', source: 'Automatic', title: 'Looked for transfers' };
	expect(linesOf([e({ ...a, undone: true }), e(a)]).length).toBe(2);
	expect(linesOf([e({ ...a, is_undo: true }), e({ ...a, is_undo: true })]).length).toBe(2);
});
test('the words of a category', () => {
	expect(categoryOf('Groceries › Tea')).toEqual({ category: 'Groceries', sub: 'Tea' });
	expect(categoryOf('No category')).toEqual({ category: '', sub: '' });
});
test('a run that breaks in two never gives two lines one key', () => {
	const a = { name: 'transfer.scan', source: 'Automatic', title: 'Looked for transfers' };
	const [x, y, z] = ['x', 'y', 'z'].map((cmd_id) => e({ ...a, cmd_id }));
	const was = new Map<string, string>();
	const first = keepKeys(linesOf([x, y, z]), was)[0].key;
	const after = keepKeys(linesOf([x, { ...y, undone: true }, z]), was).map((l) => l.key);
	expect(new Set(after).size).toBe(3);
	expect(after[0]).toBe(first);
});
test('a closed row says the change itself, and an open one groups the elements by item', () => {
	const c = (label: string, item: string | null = null) => ({ label, item, from: 'a', to: 'b', text: null });
	expect(gistOf([c('Review'), c('Category'), c('Note')])).toMatchObject({ fact: { label: 'Category' }, more: 1 });
	expect(gistOf([c('Review')])).toMatchObject({ fact: { label: 'Review' }, more: 0 });
	expect(gistOf([])).toBe(null);
	expect(byItem([c('Price', 'Dal'), c('Shop'), c('Name', 'Dal'), c('Price', 'Tea')]).map((g) => [g.item, g.changes.length])).toEqual([['', 1], ['Dal', 2], ['Tea', 1]]);
});

test('one shape for every change', () => {
	const text = (label: string, t: string) => ({ label, from: null, to: null, text: t });
	const pair = (label: string, from: string, to: string) => ({ label, from, to, text: null });
	const one = (c: any) => { const f = factsOf([c]); return [f[0].label, f[0].says[0]] as any; };
	// What was not there takes no room.
	expect(one(pair('Category', 'No category', 'Travel › Taxi'))).toEqual(['Category', { text: 'Travel › Taxi', was: undefined, as: 'category' }]);
	expect(one(pair('Category', 'Food', 'No category'))[1]).toMatchObject({ text: 'Food', gone: true, how: 'Removed' });
	expect(one(pair('Price', '₹20.00', '₹40.00'))[1]).toMatchObject({ text: '', amount: '₹40.00', how: 'was ₹20.00' });
	expect(one(pair("Asha's share", '₹20.00', '₹40.00'))).toMatchObject(['Split', { text: 'Asha', amount: '₹40.00' }]);
	expect(one(text('Bill', 'Linked: DEMO, MART (EAST) ₹1,850.00, 12-Dec-2026'))[1]).toEqual({ text: 'DEMO, MART (EAST)', amount: '₹1,850.00', how: 'Linked', gone: false });
	expect(one(text('Bill', 'Suggested: Demo Mart ₹75.50, 12-Dec-2026 (fairly sure)'))[1]).toMatchObject({ text: 'Demo Mart', amount: '₹75.50', how: 'Suggested, fairly sure' });
	expect(one(text('Bill', 'Linked: Bill'))[1]).toMatchObject({ text: 'Photo', amount: undefined });
	expect(one(text('Bill', 'Demo Mart, 3 items'))[1]).toEqual({ text: 'Demo Mart, 3 items' });
	expect(one(text('Paid back', 'Asha paid back ₹10.00'))[1]).toMatchObject({ text: 'Asha', amount: '₹10.00' });
	expect(one(text('Transfer', 'Matched with Demo Bank ₹900.00 (SBI ••4321)'))[1]).toMatchObject({ text: 'Demo Bank', amount: '₹900.00', how: 'Matched · SBI ••4321', gone: false });
	expect(one(text('Trip', 'Taken out of Goa'))[1]).toMatchObject({ text: 'Goa', gone: true, how: 'Taken out' });
	expect(one(text('Item', 'Added ₹50.00'))[1]).toMatchObject({ text: 'Added', amount: '₹50.00' });
	// A kind of change from later still shows, in the same shape.
	expect(one(text('Something new', 'Some words'))).toEqual(['Something new', { text: 'Some words' }]);
	expect(iconOf('Something new')).toBe('info');
});
test('a bill linked and split in one go: one bill, the person, and your own part', () => {
	const text = (label: string, t: string) => ({ label, from: null, to: null, text: t });
	const f = factsOf([text('Bill', 'Linked: DEMO ₹850.00, 12-Dec-2026'), text('Split', 'Added Asha ₹600.00'), text('Bill', 'Items or split edited: DEMO ₹850.00, 12-Dec-2026'), text('Lines', 'Lent ₹600.00 · No category ₹250.00')]);
	expect(f.map((x) => [x.label, x.says.map((s) => [s.text, s.amount])])).toEqual([['Bill', [['DEMO', '₹850.00']]], ['Split', [['Asha', '₹600.00']]], ['Your part', [['No category', '₹250.00']]]]);
});
test('every label that the server writes has its own icon', () => {
	const src = Object.values(import.meta.glob('../../../../crates/store/src/{activity,bill_diff}.rs', { query: '?raw', import: 'default', eager: true })).join('\n').split('mod tests')[0];
	const labels = [...src.matchAll(/Change::(?:text|pair)\(\s*"([^"]+)"/g), ...src.matchAll(/pair\(\s*&mut out,\s*\w+,\s*"([^"]+)"/g)].map((m) => m[1]).filter((l) => l !== 'Lines');
	expect(labels.length).toBeGreaterThan(15);
	expect(labels.filter((l) => iconOf(l) === 'info')).toEqual([]);
});
