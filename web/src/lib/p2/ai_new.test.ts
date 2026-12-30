import { beforeEach, expect, test, vi } from 'vitest';
const sent: any[] = [];
let n = 0;
let failOn = '';
vi.mock('./client.ts', async (o) => ({
	...(await o<any>()),
	command: vi.fn(async (name: string, args: any) => (sent.push([name, args]), { result: {} })),
	commandResult: vi.fn(async (name: string, args: any) => {
		if (failOn && args.name === failOn) throw new Error('down');
		sent.push([name, args]);
		n++;
		return { cmd: `m${n}`, result: { id: `c-new${n}` } };
	}),
	commandDone: vi.fn(async (name: string, args: any) => (sent.push([name, args]), { cmd: 'k' }))
}));
import { runWrite } from './writes.ts';

const views: any = { accounts: {}, categories: { categories: [{ id: 'c-inv', name: 'Investments', parent_id: null }] } };
beforeEach(() => {
	sent.length = 0;
	n = 0;
	failOn = '';
});

test('a new subcategory goes under its listed category, then the payment gets it, with both ids for undo', async () => {
	const r: any = await runWrite(['ai-new-category', 't1', 'Investments', 'Mutual funds', 'piggy-bank', 'expense'], { views } as any);
	expect(sent[0]).toEqual(['category.create', { name: 'Mutual funds', parent_id: 'c-inv', icon: 'piggy-bank' }]);
	expect(sent[1]).toEqual(['txn.categorise', { id: 't1', category_id: 'c-new1' }]);
	expect(r.cmds).toEqual(['m1', 'k']);
});

test('a new top category is made with its subcategory, and the payment gets the subcategory', async () => {
	const r: any = await runWrite(['ai-new-category', 't2', 'Savings', 'Savings account', 'piggy-bank', 'expense', 'wallet'], { views } as any);
	expect(sent[0]).toEqual(['category.create', { name: 'Savings', direction: 'expense', icon: 'wallet' }]);
	expect(sent[1]).toEqual(['category.create', { name: 'Savings account', parent_id: 'c-new1', icon: 'piggy-bank' }]);
	expect(sent[2]).toEqual(['txn.categorise', { id: 't2', category_id: 'c-new2' }]);
	expect(r.cmds).toEqual(['m1', 'm2', 'k']);
});

test('an old answer with no subcategory makes the top category alone', async () => {
	await runWrite(['ai-new-category', 't3', 'Pets', '', 'paw-print', 'expense'], { views } as any);
	expect(sent[0]).toEqual(['category.create', { name: 'Pets', direction: 'expense', icon: 'paw-print' }]);
});

test('when the subcategory fails, the new top category is taken back', async () => {
	failOn = 'Savings account';
	await expect(runWrite(['ai-new-category', 't4', 'Savings', 'Savings account', '', 'expense', ''], { views } as any)).rejects.toThrow();
	expect(sent.at(-1)).toEqual(['undo', { target: 'm1' }]);
});

test('the picker gives its new category an undo id', async () => {
	const r: any = await runWrite(['category-new', 'Pets', '', '', 'expense'], { views } as any);
	expect(r.cmds).toEqual(['m1']);
});
