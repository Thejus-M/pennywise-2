import { expect, test, vi } from 'vitest';
const sent: any[] = [];
vi.mock('./client.ts', async (o) => ({
	...(await o<any>()),
	command: vi.fn(async (name: string, args: any) => (sent.push([name, args]), { result: { id: 'c-new' } })),
	commandDone: vi.fn(async (name: string, args: any) => (sent.push([name, args]), { cmd: 'k' }))
}));
import { runWrite } from './writes.ts';

test('a new subcategory goes under its listed category, then the payment gets it', async () => {
	const views: any = { accounts: {}, categories: { categories: [{ id: 'c-inv', name: 'Investments', parent_id: null }] } };
	await runWrite(['ai-new-category', 't1', 'Investments', 'Mutual funds', 'piggy-bank', 'expense'], { views } as any);
	expect(sent[0]).toEqual(['category.create', { name: 'Mutual funds', parent_id: 'c-inv', icon: 'piggy-bank' }]);
	expect(sent[1]).toEqual(['txn.categorise', { id: 't1', category_id: 'c-new' }]);
	sent.length = 0;
	await runWrite(['ai-new-category', 't2', 'Pets', '', '', 'expense'], { views } as any);
	expect(sent[0]).toEqual(['category.create', { name: 'Pets', direction: 'expense' }]);
});
