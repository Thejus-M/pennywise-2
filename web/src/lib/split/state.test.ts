import { describe, expect, it } from 'vitest';
import { parseCashewSplit } from './maths';
import * as S from './state';

const LINES: S.Line[] = [
	{ line: 1, description: 'Mandi', amount: 60 },
	{ line: 2, description: 'Pepsi', amount: 40 }
];

describe('splitter state', () => {
	it('loads a new split: every line is everyone; no receipt gives one whole-bill line', () => {
		const d = S.load(null, LINES);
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
		let d = S.addPerson(S.load(null, LINES), 'A');
		d = S.toggle(d, 2, 'You');
		d = S.addPerson(d, 'B');
		expect(d.items.map((t) => t.people)).toEqual([['You', 'A', 'B'], ['A']]);
		d = S.setOverride(d, 'B', 10);
		d = S.removePerson(d, 'B');
		expect([d.people, d.items[0].people, d.overrides]).toEqual([['A'], ['You', 'A'], {}]);
	});
	it('a mode starts from an even split of the line', () => {
		let d = S.addPerson(S.addPerson(S.load(null, LINES), 'A'), 'B');
		expect(S.setMode(d, 1, 60, 'percent').items[0].values).toEqual({ You: 33.33, A: 33.33, B: 33.34 });
		expect(S.setMode(d, 1, 60, 'amount').items[0].values).toEqual({ You: 20, A: 20, B: 20 });
		d = S.setMode(d, 1, 60, 'shares');
		d = S.setValue(d, 1, 'A', 2);
		expect(S.work(d, LINES, 100).shares.A).toBeCloseTo(30 + 40 / 3, 1);
	});
	it('save: amounts per person and the detail; nobody else = unsplit; not adding up = null', () => {
		let d = S.addPerson(S.load(null, LINES), 'A');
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
		let d = S.load(null, L);
		d = S.addPerson(d, 'A');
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
