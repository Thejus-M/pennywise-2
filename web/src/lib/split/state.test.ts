import { describe, expect, it } from 'vitest';
import { lineShares, parseCashewSplit } from './maths';
import * as S from './state';
import { join, start } from './test_help.ts';

const LINES: S.Line[] = [
	{ line: 1, description: 'Mandi', amount: 60 },
	{ line: 2, description: 'Pepsi', amount: 40 }
];

describe('splitter state', () => {
	it('loads a new split: every line is everyone; no receipt gives one whole-bill line', () => {
		const d = start(null, LINES);
		expect(d.items.map((t) => t.people)).toEqual([['You'], ['You']]);
		expect(S.billLines(null, -110)).toEqual([{ line: 1, description: 'Whole bill', amount: 110 }]);
	});
	it('loads a saved split; a line not in it is everyone', () => {
		const d = S.load({ detail: { people: ['A'], items: [{ line: 1, people: ['A'], mode: 'even' }], overrides: { A: 50 } } }, LINES);
		expect(d.items[0].people).toEqual(['A']);
		expect(d.items[1].people).toEqual(['You', 'A']);
		expect(d.overrides).toEqual({ A: 50 });
	});
	it('a new person joins the lines everyone shared, not the others; removing clears them everywhere', () => {
		let d = join(start(null, LINES), 'A');
		d = S.toggle(d, 2, 'You');
		d = join(d, 'B');
		expect(d.items.map((t) => t.people)).toEqual([['You', 'A', 'B'], ['A']]);
		d = S.setOverride(d, 'B', 10);
		d = S.removePerson(d, 'B');
		expect([d.people, d.items[0].people, d.overrides]).toEqual([['A'], ['You', 'A'], {}]);
	});
	it('a mode starts from an even split of the line', () => {
		let d = join(join(start(null, LINES), 'A'), 'B');
		expect(S.setMode(d, 1, 60, 'percent').items[0].values).toEqual({ You: 33.33, A: 33.33, B: 33.34 });
		expect(S.setMode(d, 1, 60, 'amount').items[0].values).toEqual({ You: 20, A: 20, B: 20 });
		d = S.setMode(d, 1, 60, 'shares');
		d = S.setValue(d, 1, 'A', 2);
		expect(S.work(d, LINES, 100).shares.A).toBeCloseTo(30 + 40 / 3, 1);
	});
	it('save: amounts per person and the detail; nobody else = unsplit; not adding up = null', () => {
		let d = join(start(null, LINES), 'A');
		expect(S.savePayload(d, LINES, 110)).toEqual({ people: [{ person: 'A', amount: 55 }], detail: d });
		expect(S.savePayload(S.setAll(d, 'mine'), LINES, 110)).toEqual({ unsplit: true });
		d = S.setOverride(d, 'A', 500);
		expect(S.savePayload(d, LINES, 110)).toBeNull();
	});
	it('import: maps names, keeps every total', () => {
		const p = parseCashewSplit('Summary\nTotal  •  ₹110\n - - - \nMe  •  ₹50\nMandi: ₹30 / ₹60\n - - - \nAji  •  ₹60\nMandi: ₹30 / ₹60\nPepsi: ₹40\n - - -\n');
		const { draft, matched } = S.applyImport(p, 'Me', { Aji: 'MEERA V' }, LINES);
		expect(matched).toBe(2);
		expect(draft.people).toEqual(['MEERA V']);
		expect(draft.overrides).toEqual({ 'MEERA V': 60 });
		expect(draft.items[0].values).toEqual({ You: 30, 'MEERA V': 30 });
		expect(S.savePayload(draft, LINES, 110)).toMatchObject({ people: [{ person: 'MEERA V', amount: 60 }] });
	});
});

describe('clubs', () => {
	const L = [
		{ line: 1, description: 'Half Mandi', amount: 500 },
		{ line: 2, description: 'Quarter Mandi', amount: 260 },
		{ line: 3, description: 'Chicken', amount: 215 }
	];
	it('club, save, load, unclub', () => {
		let d = start(null, L);
		d = join(d, 'A');
		d = S.club(d, L, [1, 2]);
		expect(S.rows(d, L).map((r) => r.description)).toEqual(['Half Mandi + Quarter Mandi', 'Chicken']);
		expect(d.items.map((t) => t.line)).toEqual(['c1', 3]);
		const p: any = S.savePayload(d, L, 975);
		expect(p.people[0].amount).toBeCloseTo(487.5, 2);
		const back = S.load({ detail: p.detail }, L);
		expect(back.clubs).toEqual([{ id: 'c1', name: '', lines: [1, 2] }]);
		expect(S.unclub(back, L, 'c1').items.map((t) => t.line)).toEqual([1, 2, 3]);
		const b = S.breakdown(d, L, 975, 'A');
		expect(b.total).toBeCloseTo(487.5, 2);
	});
});

describe('who had what on a saved split', () => {
	const L = [
		{ line: 1, description: 'Half', amount: 300 },
		{ line: 2, description: 'Quarter', amount: 300 },
		{ line: 3, description: 'Tea', amount: 400 }
	];
	const people = [{ person: 'A', share: 310 }, { person: 'B', share: 310 }];
	const saved = { people: ['A', 'B'], clubs: [{ id: 'c1', name: '', lines: [1, 2] }], items: [{ line: 'c1', people: ['A', 'B'] }, { line: 3, people: ['You'] }], overrides: {} };

	it('uses the saved detail; a club gives its people to each of its lines', () => {
		const d = S.itemDetail(saved, people, null, L, 1030);
		expect(d).toBe(saved);
		expect([1, 2, 3].map((l) => S.whoHad(d, l))).toEqual([['A', 'B'], ['A', 'B'], ['You']]);
		expect(S.whoHad(null, 1)).toBeNull();
	});
	it('does not use a detail that misses someone with a part', () => {
		expect(S.itemDetail(saved, [...people, { person: 'C', share: 1 }], null, L, 1030)).toBeNull();
		expect(S.itemDetail({ by_bill: 'x' }, people, {}, L, 1030)).toBeNull();
	});
	it('works it out from the picks on the bill, and keeps the saved amounts', () => {
		const assign = { 1: { people: ['a', 'B'], me: false }, 2: { people: ['A', 'B'], me: false } };
		const d = S.itemDetail({ by_bill: 'x' }, people, assign, L, 1030);
		expect(d.derived).toBe(true);
		expect(d.items.map((t: any) => t.people)).toEqual([['A', 'B'], ['A', 'B'], ['You']]);
		expect(d.overrides).toEqual({}); // 300 each and a third of 30: the same as saved
		const byPrice = [{ person: 'A', share: 309 }, { person: 'B', share: 309 }];
		const e = S.itemDetail({ by_bill: 'x' }, byPrice, assign, L, 1030);
		expect(e.overrides).toEqual({ A: 309, B: 309 });
		const draft = S.load({ people: byPrice, paid: 1030, detail: e }, L);
		expect(S.work(draft, L, 1030).mine).toBe(412);
	});
	it('a split by amount only opens with the saved amounts', () => {
		const draft = S.load({ people: [{ person: 'A', share: 100 }], paid: 1000, detail: null }, L);
		expect(S.work(draft, L, 1000).shares).toEqual({ A: 100 });
	});
	it("each person's line-by-line total equals their share, and all shares add up to what was paid", () => {
		const lines: S.Line[] = [
			{ line: 1, description: 'Mandi', amount: 330 },
			{ line: 2, description: 'Chicken', amount: 215 },
			{ line: 3, description: 'Pepsi', amount: 40 }
		];
		const paid = 650; // 585 of items + 65 of tax and charges
		let d = join(join(start(null, lines), 'A'), 'B');
		d = S.toggle(d, 1, 'A');
		d = S.toggle(d, 1, 'B');
		d = S.toggle(d, 2, 'B');
		const r = S.work(d, lines, paid);
		const extras = [{ label: 'Tax', amount: 65 }];
		let sum = 0;
		for (const n of ['You', 'A', 'B']) {
			const bd = S.breakdown(d, lines, paid, n, extras);
			const share = n === 'You' ? r.mine : r.shares[n];
			expect(bd.total).toBeCloseTo(share, 2);
			expect(bd.lines.reduce((a: number, l: any) => a + l.amount, 0) + bd.extras.reduce((a: number, x: any) => a + x.amount, 0) + bd.adjust).toBeCloseTo(bd.total, 2);
			sum += bd.total;
		}
		expect(sum).toBeCloseTo(paid, 2);
	});
	it('an item split by percent, shares or amount gives parts that add up to the item', () => {
		const lines: S.Line[] = [{ line: 1, description: 'Mandi', amount: 300 }];
		const d = join(start(null, lines), 'A'); // joins the line everyone shared
		for (const [mode, vals] of [
			['percent', { You: 60, A: 40 }],
			['shares', { You: 2, A: 1 }],
			['amount', { You: 100, A: 200 }]
		] as const) {
			let x = S.setMode(d, 1, 300, mode);
			for (const [n, v] of Object.entries(vals)) x = S.setValue(x, 1, n, v);
			const parts = lineShares(x, 1, 300);
			expect(parts.reduce((a: number, p: any) => a + p.amount, 0)).toBeCloseTo(300, 2);
		}
		const pct = S.setValue(S.setValue(S.setMode(d, 1, 300, 'percent'), 1, 'You', 60), 1, 'A', 40);
		expect(Object.fromEntries(lineShares(pct, 1, 300).map((p: any) => [p.name, p.amount]))).toEqual({ You: 180, A: 120 });
	});
	it('the whole payment split at once: percent, amount, shares, equally', () => {
		const lines: S.Line[] = [{ line: 1, description: 'A', amount: 600 }, { line: 2, description: 'B', amount: 400 }];
		const paid = 402; // the same cases as in crates/store/tests/bill.rs
		const items = S.toggle(join(join(start(null, lines), 'Asha'), 'Ravi'), 1, 'Ravi');
		const by = (mode: S.WholeMode, values: Record<string, number>) => {
			const d = S.setWhole(items, { mode, values });
			const st = S.splitState(d, lines, paid);
			return st.problem ? st.problem.text : [st.res.mine, st.res.shares.Asha, st.res.shares.Ravi];
		};
		expect(by('percent', { Asha: 50, Ravi: 12.5 })).toEqual([150.75, 201, 50.25]);
		expect(by('amount', { Asha: 200 })).toEqual([101, 200, 101]);
		expect(by('shares', { Asha: 2 })).toEqual([100.5, 201, 100.5]);
		expect(by('percent', { You: 0 })).toEqual([0, 201, 201]);
		expect(by('percent', { You: 33, Asha: 33, Ravi: 33 })).toEqual([134, 134, 134]);
		expect(by('equal', {})).toEqual([134, 134, 134]);
		expect(by('percent', { Asha: 101 })).toBe('1% too much');
		expect(by('percent', { You: 50, Asha: 40, Ravi: 0 })).toBe('10% left to give');
		expect(by('amount', { You: 2, Asha: 100, Ravi: 100 })).toBe('₹200.00 left to give');
		expect(by('amount', { Asha: 402.01 })).toBe('₹0.01 too much');
		expect(by('shares', { You: 0, Asha: 0, Ravi: 0 })).toBe('Nobody has a share');
		// Saved and opened again: what was typed is there, and the items are not lost.
		const d = S.setWhole(items, { mode: 'percent', values: { Asha: 50 } });
		const sent: any = S.savePayload(d, lines, paid);
		expect(sent.people).toEqual([{ person: 'Asha', amount: 201 }, { person: 'Ravi', amount: 100.5 }]);
		const again = S.load({ people: [], detail: sent.detail, paid }, lines);
		expect(again.whole).toEqual({ mode: 'percent', values: { Asha: 50 } });
		expect(S.setWhole(again, null).items).toEqual(items.items);
		// A change of one item is a split by item.
		expect(S.toggle(again, 2, 'Asha').whole).toBeUndefined();
		expect(S.removePerson(again, 'Asha').whole).toEqual({ mode: 'percent', values: {} });
		expect(S.personPct(275, 1100)).toBe(25);
	});
	it('an older split of a payment with no items opens with its percentages', () => {
		const lines = S.billLines(null, 300);
		const detail = { people: ['Asha'], items: [{ line: 1, people: ['You', 'Asha'], mode: 'percent', values: { You: 60, Asha: 40 } }], overrides: {} };
		expect(S.load({ people: [], detail, paid: 300 }, lines).whole).toEqual({ mode: 'percent', values: { You: 60, Asha: 40 } });
	});

	it('a split without me: the others pay everything, my part is 0, the sum is the payment', () => {
		const lines: S.Line[] = [{ line: 1, description: 'A', amount: 600 }, { line: 2, description: 'B', amount: 400 }];
		const paid = 1100;
		let d = join(join(start(null, lines), 'Ravi'), 'Asha');
		expect(S.includesMe(d)).toBe(true);
		d = S.setIncludeMe(d, false);
		expect(S.includesMe(d)).toBe(false);
		const r = S.work(d, lines, paid);
		expect(r.mine).toBe(0);
		expect((r.shares.Ravi ?? 0) + (r.shares.Asha ?? 0)).toBeCloseTo(1100, 2);
		expect(S.includesMe(S.setIncludeMe(d, true))).toBe(true);
		// nobody else: nothing changes
		const solo = start(null, lines);
		expect(S.setIncludeMe(solo, false)).toBe(solo);
	});
	it('apportion adds up to the total to the paisa and skips zero weights', () => {
		const a = S.apportion(16.19, { You: 1, Ravi: 1, Asha: 1 });
		expect(Math.round((a.You + a.Ravi + a.Asha) * 100)).toBe(1619);
		const b = S.apportion(10, { You: 0, Ravi: 3, Asha: 1 });
		expect(b).toEqual({ You: 0, Ravi: 7.5, Asha: 2.5 });
	});
	it('extras by percentage: each person pays the tax in the same share as their items; equal is the default', () => {
		const lines: S.Line[] = [{ line: 1, description: 'A', amount: 600 }, { line: 2, description: 'B', amount: 400 }];
		const paid = 1100; // 100 extras
		let d = join(join(start(null, lines), 'Ravi'), 'Asha');
		expect(S.work(d, lines, paid).extrasMode).toBe('equal');
		// You: nothing of A, all of B? Make it uneven: A to Ravi only, B shared by You and Asha
		d = { ...d, items: [{ ...d.items[0], people: ['Ravi'] }, { ...d.items[1], people: ['You', 'Asha'] }] };
		d = S.setExtras(d, 'percent');
		const r = S.work(d, lines, paid);
		expect(r.extrasMode).toBe('percent');
		expect(r.extraOf.Ravi).toBeCloseTo(60, 2); // 600 of 1000 items
		expect(r.extraOf.You).toBeCloseTo(20, 2);
		expect(r.extraOf.Asha).toBeCloseTo(20, 2);
		expect(r.mine + r.shares.Ravi + r.shares.Asha).toBeCloseTo(1100, 2);
		expect(r.shares.Ravi).toBeCloseTo(660, 2);
		expect(S.work(S.setExtras(d, 'equal'), lines, paid).extrasMode).toBe('equal');
		const b = S.breakdown(d, lines, paid, 'Ravi', [{ label: 'GST', amount: 100 }]);
		expect(b.extras.reduce((a: number, x: any) => a + x.amount, 0)).toBeCloseTo(60, 2);
	});
	it('You out of the split: mine is exactly 0 (no -0.01), the others add to the payment', () => {
		const lines: S.Line[] = [{ line: 1, description: 'A', amount: 250 }, { line: 2, description: 'B', amount: 290 }, { line: 3, description: 'C', amount: 150 }];
		const paid = 725; // 35 of tax and round off
		let d = join(join(join(start(null, lines), 'KK'), 'SM'), 'AR');
		d = S.setIncludeMe(d, false);
		const r = S.work(d, lines, paid);
		expect(r.youOut).toBe(true);
		expect(r.mine).toBe(0);
		expect(r.ok).toBe(true);
		expect(Math.round((r.shares.KK + r.shares.SM + r.shares.AR) * 100)).toBe(72500);
		expect(r.extraOf.You).toBe(0);
		const back = S.work(S.setIncludeMe(d, true), lines, paid);
		expect(back.youOut).toBe(false);
	});
});

describe('does it add up', () => {
	const L = [{ line: 1, description: 'Dal', amount: 168 }, { line: 2, description: 'Rice', amount: 100 }];
	const base = () => join(join(start(null, L), 'Asha'), 'Karan');
	const put = (mode: S.Mode, v: Record<string, number>) => Object.entries(v).reduce((d, [n, x]) => S.setValue(d, 1, n, x), S.setMode(base(), 1, 168, mode));
	const say = (d: S.Draft) => { const s = S.splitState(d, L, 268); return [s.ok, s.problem?.text, s.problem?.line ?? s.problem?.person]; };
	it('names the line and what is wrong with it', () => {
		expect(say(base())).toEqual([true, undefined, undefined]);
		expect(say(put('amount', { You: 56, Asha: 56, Karan: 42.73 }))).toEqual([false, 'Dal: ₹13.27 not given to anyone', 1]);
		expect(say(put('amount', { You: 56, Asha: 56, Karan: 76 }))).toEqual([false, 'Dal: ₹20.00 too much', 1]);
		expect(say(put('percent', { You: 10, Asha: 10, Karan: 10 }))).toEqual([false, 'Dal: 70% still to give', 1]);
		expect(say(put('percent', { You: 33.3, Asha: 33.3, Karan: 33.3 }))[0]).toBe(true);
		expect(say(put('shares', { You: 0, Asha: 0, Karan: 0 }))).toEqual([false, 'Dal: Nobody has a share', 1]);
		expect(S.savePayload(put('percent', { You: 10, Asha: 10, Karan: 10 }), L, 268)).toBeNull();
	});
	it('typed totals above the payment: the person with the largest one', () => {
		expect(say(S.setOverride(S.setOverride(base(), 'Asha', 300), 'Karan', 20))).toEqual([false, 'Typed totals are ₹52.00 more than the ₹268.00 paid', 'Asha']);
	});
	it('a typed total for every other person: a line that does not add up blocks nothing', () => {
		const d = S.setOverride(S.setOverride(put('percent', { You: 10, Asha: 10, Karan: 10 }), 'Asha', 80), 'Karan', 80);
		expect(say(d)[0]).toBe(true);
	});
	it('the quantity is not said twice', () => {
		const q = (description: string, qty: number) => S.qtyText({ line: 1, description, amount: 1, qty });
		expect([q('Naan x4', 4), q('Paneer 200g', 200), q('Naan', 4), q('Coke 1.4 l', 4), q('Fish', 0.5)]).toEqual(['', '', ' × 4', ' × 4', '']);
	});
	it('an older split of one line opens as it was saved', () => {
		const one = [{ line: 1, description: 'Whole bill', amount: 300 }];
		const open = (item: object) => S.splitState(S.load({ paid: 300, people: [], detail: { people: ['Asha'], items: [{ line: 1, ...item }], overrides: {} } } as any, one), one, 300);
		for (const [item, asha] of [
			[{ people: ['Asha'], mode: 'percent', values: { Asha: 50 } }, 300],
			[{ people: ['You', 'Asha'], mode: 'amount', values: { You: 149.95, Asha: 150 } }, 150],
			[{ people: ['You', 'Asha'], mode: 'percent', values: { You: 60, Asha: 40 } }, 120]
		] as [object, number][]) {
			const now = open(item);
			expect([now.ok, now.res.shares.Asha]).toEqual([true, asha]);
		}
	});
});

describe('an item first, then its people', () => {
	const L = [{ line: 1, description: 'Dosa', amount: 100 }, { line: 2, description: 'Tea', amount: 40 }, { line: 3, description: 'Vada', amount: 60 }];
	it('nobody is on an item before the user says so, not even You', () => {
		let d = S.load(null, L);
		expect(d.items.map((t) => t.people)).toEqual([[], [], []]);
		d = S.pick(d, 1, 'Asha');
		expect([d.people, d.items.map((t) => t.people)]).toEqual([['Asha'], [['Asha'], [], []]]);
		// It waits for the others, and what nobody has is not shown as mine.
		const st = S.splitState(d, L, 200);
		expect([st.ok, st.problem?.open, st.problem?.text, S.minePart(d, L, st.res)]).toEqual([false, true, '2 items: who had them?', 0]);
		expect(S.savePayload(d, L, 200)).toBeNull();
		d = S.pick(S.pick(d, 2, 'You'), 2, 'Asha');
		expect(d.items[1].people).toEqual(['You', 'Asha']);
		d = S.restMine(d);
		expect(S.savePayload(d, L, 200)).toMatchObject({ people: [{ person: 'Asha', amount: 120 }] });
	});
	it('somebody who joins for one item is on no other one, and leaves with their last item', () => {
		let d = S.pick(S.pick(S.load(null, L), 1, 'You'), 2, 'Asha');
		expect(d.items.map((t) => t.people)).toEqual([['You'], ['Asha'], []]);
		d = S.pick(d, 2, 'Asha');
		expect(d.people).toEqual([]);
	});
	it('a saved line of nobody is mine, as it was paid', () => {
		const d = S.load({ paid: 200, people: [{ person: 'Asha', share: 100 }], detail: { people: ['Asha'], items: [{ line: 1, people: ['Asha'] }, { line: 2, people: [] }, { line: 3, people: ['You'] }] } }, L);
		expect(S.splitState(d, L, 200).ok).toBe(true);
	});
	it('tax on top is shared equally or by percentage; tax in the prices changes nothing', () => {
		const d = S.restMine(S.pick(S.load(null, L), 1, 'Asha'));
		expect(S.work(d, L, 220).shares.Asha).toBe(110);
		expect(S.work(S.setExtras(S.pick(d, 2, 'Asha'), 'percent'), L, 220).shares.Asha).toBeCloseTo(132, 2);
		expect(S.work(d, L, 200).extras).toBe(0);
	});
});
