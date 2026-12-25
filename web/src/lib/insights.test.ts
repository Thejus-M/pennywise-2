import { describe, expect, it } from 'vitest';
import { tripsInPeriod, owedToMe, categorySpend, cumulative, dailySpend, daysInMonth, freshness, shiftYm, spentToDay, dailyIncome, fyOf, fyLabel, inPeriod, periodMonths, periodSummary, transfersOut, categoryChanges, topSources, balanceSeries, axisSteps, shortRupees, monthBars, periodIsNow } from './insights';
import * as M from './model/widget.js';

const rows = [
	{ id: '1', date: '2026-11-01', amount: -100, category: 'Food' },
	{ id: '2', date: '2026-11-01', amount: -50, category: 'Fuel' },
	{ id: '3', date: '2026-11-03', amount: 30, refundOf: '1', category: 'Food' },
	{ id: '4', date: '2026-11-03', amount: 500 },
	{ id: '5', date: '2026-11-04', amount: -200, transferId: '5>6' },
	{ id: '6', date: '2026-11-04', amount: 200, transferId: '5>6' },
	{ id: '7', date: '2026-10-31', amount: -999, category: 'Food' }
].map((t) => ({ currency: 'INR', ...t }));

describe('insights', () => {
	it('month helpers', () => {
		expect(daysInMonth('2026-02')).toBe(28);
		expect(shiftYm('2026-01', -1)).toBe('2025-12');
	});
	it('daily spend: a refund is not counted, its purchase only for the part kept', () => {
		const days = dailySpend(rows, '2026-11');
		expect(days[0]).toBe(120); // 100 less the 30 refunded, plus 50
		expect(days[2]).toBe(0); // the refund day: nothing
		const total = days.reduce((s, v) => s + v, 0);
		expect(total).toBe(periodSummary(rows, '2026-11').spent);
		expect(cumulative(days)[2]).toBe(120);
	});
	it('summary: refunds are neither income nor spending', () => {
		const s = periodSummary(rows, '2026-11');
		expect([s.spent, s.income, s.refunded, s.net]).toEqual([120, 500, 30, 380]);
	});
	it('category spend leaves refunds out and skips transfers', () => {
		const c = categorySpend(rows, '2026-11');
		expect(c.map((x) => [x.name, x.amount])).toEqual([
			['Food', 70],
			['Fuel', 50]
		]);
		expect(c.reduce((s, x) => s + x.share, 0)).toBeCloseTo(1);
	});
	it('spend to the same day', () => {
		expect(spentToDay(rows, '2026-11', 2)).toBe(120);
	});
	it('freshness', () => {
		const now = new Date('2026-11-20T12:00:00').getTime();
		expect(freshness('2026-11-20T09:00:00', 'done', now)).toBe('fresh');
		expect(freshness('2026-11-10T09:00:00', 'done', now)).toBe('stale');
		expect(freshness('2026-11-20T09:00:00', 'error', now)).toBe('failed');
		expect(freshness(undefined, undefined, now)).toBe('never');
		expect(freshness('2026-11-20T09:00:00', 'done', now, 48, true)).toBe('mismatch');
		expect(freshness('2026-11-19T09:00:00', 'done', now, 12)).toBe('stale');
	});
});

import { against, categoryUsual, heatDays, paceWords, periodWords, sameSpan, topPayees, usualPace } from './insights';

describe('dashboard helpers', () => {
	const hist = [
		{ id: 'a', date: '2026-08-05', amount: -100, category: 'Food' },
		{ id: 'b', date: '2026-09-05', amount: -300, category: 'Food' },
		{ id: 'c', date: '2026-10-05', amount: -200, category: 'Food' },
		{ id: 'd', date: '2026-10-06', amount: -50, category: 'Fuel' },
		{ id: 'e', date: '2026-11-02', amount: -80, groupKey: 'g1', merchant: 'Cafe', category: 'Food' },
		{ id: 'f', date: '2026-11-03', amount: -20, groupKey: 'g1', merchant: 'Cafe', category: 'Food' },
		{ id: 'g', date: '2026-11-04', amount: -500, groupKey: 'g2', merchant: 'Rent' }
	];
	it('usual = median of the 3 months before', () => {
		const u = categoryUsual(hist, '2026-11', '2026-12-10');
		expect([u.by.get('Food'), u.by.get('Fuel'), u.periods]).toEqual([200, 0, 3]);
	});
	it('a month that still runs is compared up to the same day', () => {
		const on = (d: string) => categoryUsual(hist, '2026-11', d).by.get('Food') ?? 0;
		expect([on('2026-11-04'), on('2026-11-05'), on('2026-11-30')]).toEqual([0, 200, 200]);
		expect(sameSpan('2026-03', 1, '2026-03-30')).toBe('R:2026-02-01:2026-02-28');
		expect(sameSpan('FY-2026', 1, '2026-12-24')).toBe('R:2025-04-01:2025-12-24');
		expect(sameSpan('R:2026-12-11:2026-12-20', 1, '2026-12-12')).toBe('R:2026-12-01:2026-12-02');
	});
	it('"new" only when there was no payment before; no data is not a zero', () => {
		const u = categoryUsual([...hist, { id: 'o', date: '2025-01-01', amount: -9, category: 'Old' }], '2026-11', '2026-11-20');
		expect([u.seen.has('Old'), u.seen.has('Uncategorized')]).toEqual([true, false]);
		expect(categoryUsual(hist, '2026-08', '2026-11-20').periods).toBe(0);
		expect(categoryUsual(hist.slice(2), '2026-11', '2026-12-10').by.get('Food')).toBe(200);
	});
	it('small moves are as usual', () => {
		expect([against(180, 100), against(1090, 1000), against(1500, 1000), against(100, 1000)]).toEqual(['same', 'same', 'more', 'less']);
	});
	it('period words', () => {
		expect(['2026-11', '2026-10', 'FY-2026', 'FY-2025', 'R:2026-11-01:2026-11-05'].map((p) => periodWords(p, '2026-11-20'))).toEqual(['this month', 'in October 2026', 'this year', 'in FY 25-26', 'in this period']);
	});
	it('top payees', () => {
		const p = topPayees(hist, '2026-11', (t) => t.merchant);
		expect(p.map((x) => [x.name, x.amount, x.count])).toEqual([
			['Rent', 500, 1],
			['Cafe', 100, 2]
		]);
	});
	it('heat days', () => {
		const h = heatDays(hist, '2026-11', ['2026-11-30']);
		expect(h).toHaveLength(30);
		expect(h[0].level).toBe(0);
		expect(h[3].level).toBe(4);
		expect(h[29].due).toBe(true);
	});
});

describe('usual pace', () => {
	const row = (date: string, amount: number) => ({ id: date + amount, date, amount });
	it('has the rent from the day it comes, and ends at the whole usual month', () => {
		const rows = ['2026-08', '2026-09', '2026-10'].flatMap((m, i) => [row(`${m}-03`, -18000), row(`${m}-20`, -100 * (i + 1))]);
		const { pace, months } = usualPace(rows, '2026-11');
		expect([pace.length, months, pace[1], pace[2], pace[18], pace[29]]).toEqual([30, 3, 0, 18000, 18000, 18200]);
	});
	it('a short month keeps its last value; the last day of a short month has a whole long one', () => {
		expect(usualPace([row('2026-02-28', -50)], '2026-03').pace[30]).toBe(50);
		expect(usualPace([row('2026-01-31', -50)], '2026-02').pace.slice(-2)).toEqual([0, 50]);
	});
	it('empty months do not count; no history is no line', () => {
		expect(usualPace([row('2026-10-02', -500)], '2026-11')).toMatchObject({ months: 1 });
		expect(usualPace([], '2026-11')).toEqual({ pace: [], months: 0 });
	});
	it('says it in words', () => {
		const m = (n: number) => `₹${n}`;
		expect([paceWords(120, 100, m), paceWords(60, 100, m), paceWords(104, 100, m)]).toEqual(['₹20 above usual', '₹40 below usual', 'About usual']);
	});
});

describe('heat strip', () => {
	it('money in leaves out transfers and refunds', () => {
		const rows = [
			{ date: '2026-11-02', amount: 5000 },
			{ date: '2026-11-02', amount: 300, refundOf: 'x' },
			{ date: '2026-11-03', amount: 1000, transferId: 't' }
		];
		const inc = dailyIncome(rows, '2026-11');
		expect(inc[1]).toBe(5000);
		expect(inc[2]).toBe(0);
		expect(heatDays(rows, '2026-11')[1].income).toBe(5000);
	});
	it('one rent day does not make all other days look the same', () => {
		const rows = [18000, 50, 400, 900, 2000].map((v, i) => ({ id: String(i), date: `2026-11-0${i + 1}`, amount: -v }));
		expect(heatDays(rows, '2026-11').slice(0, 6).map((d) => d.level)).toEqual([4, 1, 2, 3, 4, 0]);
	});
});

describe('financial year', () => {
	it('splits on 1 April', () => {
		expect(fyOf('2026-03-31')).toBe('FY-2025');
		expect(fyOf('2026-04-01')).toBe('FY-2026');
		expect(fyLabel('FY-2026')).toBe('FY 26-27');
		expect(fyLabel('FY-1999')).toBe('FY 99-00');
	});
	it('holds April to March', () => {
		expect(inPeriod('2026-04-01', 'FY-2026')).toBe(true);
		expect(inPeriod('2027-03-31', 'FY-2026')).toBe(true);
		expect(inPeriod('2026-03-31', 'FY-2026')).toBe(false);
		expect(periodMonths('FY-2026')[0]).toBe('2026-04');
		expect(periodMonths('FY-2026')[11]).toBe('2027-03');
	});
	it('sums the months and counts category spend over the year', () => {
		const rows = [
			{ date: '2026-04-02', amount: -100, category: 'Food' },
			{ date: '2027-01-02', amount: -50, category: 'Food' },
			{ date: '2026-03-30', amount: -999, category: 'Food' },
			{ date: '2026-06-01', amount: 1000 }
		];
		const s = periodSummary(rows, 'FY-2026');
		expect(s.spent).toBe(150);
		expect(s.income).toBe(1000);
		expect(categorySpend(rows, 'FY-2026')[0].amount).toBe(150);
	});
});

describe('left out of spending', () => {
	it('sums the out side of transfers in the period, fee left out', () => {
		const rows = [
			{ date: '2026-11-02', amount: -5000, transferId: 'a' },
			{ date: '2026-11-02', amount: 5000, transferId: 'a' },
			{ date: '2026-11-03', amount: -2010, transferId: 'b', transferFee: 10 },
			{ date: '2026-11-04', amount: -300, transferSelf: true },
			{ date: '2026-10-30', amount: -999, transferId: 'c' },
			{ date: '2026-11-05', amount: -50 }
		];
		expect(transfersOut(rows, '2026-11')).toBe(7300);
	});
});

describe('bank charge on a transfer', () => {
	const rows = [{ date: '2026-11-03', amount: -2010, transferId: 'b', transferFee: 10 }, { date: '2026-11-03', amount: 2000, transferId: 'b' }];
	it('counts only the fee as spending, under bank fees', () => {
		expect(dailySpend(rows, '2026-11')[2]).toBe(10);
		expect(categorySpend(rows, '2026-11')).toEqual([{ name: 'Bank & Card Fees', amount: 10, count: 1, share: 1 }]);
		expect(periodSummary(rows, '2026-11').spent).toBe(10);
	});
});

describe('changes and sources', () => {
	it('ranks the biggest moves both ways, a missing category as a fall', () => {
		const list = [{ name: 'Food', amount: 900, share: 0.9, count: 3 }, { name: 'Fuel', amount: 100, share: 0.1, count: 1 }];
		const usual = new Map([['Food', 300], ['Fuel', 120], ['Rent', 5000]]);
		const ch = categoryChanges(list, usual);
		expect(ch.map((c) => c.name)).toEqual(['Rent', 'Food', 'Fuel']);
		expect(ch[0].change).toBe(-5000);
		expect(ch[1].change).toBe(600);
	});
	it('money-in sources leave out transfers and refunds', () => {
		const rows = [
			{ date: '2026-11-01', amount: 50000, groupKey: 'acme' },
			{ date: '2026-11-15', amount: 2000, groupKey: 'acme' },
			{ date: '2026-11-02', amount: 9000, groupKey: 'me', transferId: 'x' },
			{ date: '2026-11-03', amount: 300, groupKey: 'shop', refundOf: 'y' }
		];
		const s = topSources(rows, '2026-11', (t) => t.groupKey);
		expect(s).toEqual([{ key: 'acme', name: 'acme', amount: 52000, count: 2, category: '' }]);
	});
});

describe('balance series', () => {
	it('keeps the last balance of each day, oldest first, inside the window', () => {
		const rows = [
			{ accountId: 'A', date: '2026-11-20', balance: 900 },
			{ accountId: 'A', date: '2026-11-20', balance: 950 },
			{ accountId: 'A', date: '2026-11-10', balance: 1000, balanceDerived: true },
			{ accountId: 'B', date: '2026-11-15', balance: 5 },
			{ accountId: 'A', date: '2026-01-01', balance: 1 }
		];
		const s = balanceSeries(rows, 'A', '2026-11-21');
		expect(s.points).toEqual([{ date: '2026-11-10', balance: 1000 }, { date: '2026-11-20', balance: 900 }]);
		expect(s.derived).toBe(true);
	});
});

describe('categorySpend with item categories', () => {
	it('splits a bill by its categoryParts', () => {
		const rows: any[] = [{ id: 'a', date: '2026-11-02', amount: -300, category: 'Groceries',
			categoryParts: [{ category: 'Groceries', subcategory: '', amount: 240 }, { category: 'Personal Care', subcategory: '', amount: 60 }] }];
		const list = categorySpend(rows, '2026-11');
		expect(list.map((x) => [x.name, x.amount])).toEqual([['Groceries', 240], ['Personal Care', 60]]);
	});
});

describe('group payments', () => {
	const rows: any[] = [
		{ id: 'p', date: '2026-11-05', amount: -1200, category: 'Food Out', split: { myShare: 300, paid: 1200, people: [{ person: 'Ashwin', share: 300, settled: true }, { person: 'Riya', share: 600, settled: false }] } },
		{ id: 'b', date: '2026-11-06', amount: 300, repays: { repays: 'p', person: 'Ashwin' } }
	];
	it('counts only my share, and a repayment is not income', () => {
		const s = periodSummary(rows, '2026-11');
		expect([s.spent, s.income]).toEqual([300, 0]);
		expect(categorySpend(rows, '2026-11')[0].amount).toBe(300);
	});
	it('lists what is still owed', () => {
		expect(owedToMe(rows).map((o) => [o.person, o.amount])).toEqual([['Riya', 600]]);
	});
});

describe('trips', () => {
	const rows: any[] = [
		{ id: 'h', date: '2026-12-12', amount: -3000, category: 'Stay', tripId: 1 },
		{ id: 'd', date: '2026-12-13', amount: -1200, category: 'Food Out', tripId: 1, split: { myShare: 300, paid: 1200, people: [] } },
		{ id: 'j', date: '2027-01-02', amount: -500, category: 'Transport', tripId: 1 },
		{ id: 'g', date: '2026-12-20', amount: -100, category: 'Groceries' }
	];
	const trips = [{ id: 1, name: 'Goa', start: '2026-12-12', end: '2027-01-02', total: 3800 }];
	it('leaves trip rows out of everyday spending', () => {
		expect(categorySpend(rows, '2026-12').map((x) => x.name)).toEqual(['Groceries']);
		const s = periodSummary(rows, '2026-12');
		expect([s.spent, s.trips]).toEqual([100, 3300]);
		expect((usualPace(rows, '2027-02').pace.at(-1) ?? 0)).toBe(100);
	});
	it('shows each trip as one figure per period', () => {
		expect(tripsInPeriod(rows, trips, '2026-12')).toEqual([{ id: 1, name: 'Goa', start: '2026-12-12', end: '2027-01-02', total: 3800, amount: 3300, count: 2 }]);
		expect(tripsInPeriod(rows, trips, '2027-01')[0].amount).toBe(500);
	});
});

import { clipToMonth, inPeriod as inP, periodMonths as pMonths, periodName as pName, shiftPeriod as shiftP, periodRange as pRange } from './insights';
describe('custom range periods', () => {
	const p = 'R:2026-11-10:2026-12-05';
	it('range, months, membership', () => {
		expect(pRange(p)).toEqual(['2026-11-10', '2026-12-05']);
		expect(pMonths(p)).toEqual(['2026-11', '2026-12']);
		expect(inP('2026-11-10', p)).toBe(true);
		expect(inP('2026-12-06', p)).toBe(false);
	});
	it('shifts by its own length and clips to a month', () => {
		expect(shiftP('R:2026-11-10:2026-11-16', -1)).toBe('R:2026-11-03:2026-11-09');
		expect(clipToMonth(p, '2026-12')).toBe('R:2026-12-01:2026-12-05');
		expect(clipToMonth('R:2026-11-01:2026-12-31', '2026-11')).toBe('2026-11');
		expect(pName('R:2026-11-10:2026-11-16')).toMatch(/10 Nov.*16 Nov 2026/);
	});
});

import { shownSums } from './insights';
it('the sums over a filtered list follow the rules of Home', () => {
	const t = (o: any) => ({ id: Math.random().toString(), date: '2026-12-01', merchant: 'x', ...o });
	const lunch = t({ id: 'lunch', amount: -900, split: { myShare: 300 } });
	const shoes = t({ id: 'shoes', amount: -1000 });
	const back = t({ amount: 400, refundOf: 'shoes' });
	const all: any[] = [lunch, shoes, back, t({ amount: 600, repays: 'lunch' }), t({ amount: 5000 }), t({ amount: -2000, transferId: 'a>b' }), t({ amount: -50, tripId: 'goa' })];
	expect(shownSums(all, all)).toEqual({ spent: 950, came: 5000 });
	// The refund is not in the filtered list, and still counts.
	expect(shownSums([shoes], all)).toEqual({ spent: 600, came: 0 });
	// A bill with several categories: under a category filter only its part counts.
	const shop = t({ amount: -1500, category: 'Shopping', categoryParts: [{ category: 'Shopping', subcategory: '', amount: 1400 }, { category: 'Groceries', subcategory: 'Tea', amount: 100 }] });
	expect(shownSums([shop], [shop], [{ c: 'Groceries', s: '' }]).spent).toBe(100);
	expect(shownSums([shop], [shop], [{ c: 'Groceries', s: 'Tea' }, { c: 'Shopping', s: '' }]).spent).toBe(1500);
	expect(shownSums([shop], [shop]).spent).toBe(1500);
});

import { creditTone, dataAge } from './insights';
it('the age of the figures is the oldest bank, by name when it is too old', () => {
	const now = Date.parse('2026-12-24T12:00:00Z');
	const at = (h: number) => new Date(now - h * 3_600_000).toISOString();
	expect(dataAge([{ label: 'SBI' }], now)).toBeNull();
	expect(dataAge([{ label: 'SBI', at: at(2) }, { label: 'HDFC', at: at(5) }, { label: 'ICICI' }], now)).toEqual({ text: 'Fetched 5h ago', old: false });
	expect(dataAge([{ label: 'SBI', at: at(2) }, { label: 'HDFC', at: at(240) }], now)).toEqual({ text: 'HDFC fetched 10d ago', old: true });
	expect([creditTone(22), creditTone(30), creditTone(50)]).toEqual(['var(--accent)', 'var(--pending)', 'var(--debit)']);
});

describe('chart amounts and month bars', () => {
	it('two or three round lines, never above the top', () => {
		for (const max of [3, 95, 940, 12_345, 51_497, 60_000, 149_999, 2_300_000]) {
			const s = axisSteps(max);
			expect(s.length).toBeGreaterThan(0);
			expect(s.length).toBeLessThanOrEqual(3);
			expect(s.at(-1)!).toBeLessThanOrEqual(max);
		}
		expect(axisSteps(60_000)).toEqual([20_000, 40_000, 60_000]);
		expect(axisSteps(0)).toEqual([]);
	});
	it('short amounts in thousands, lakh and crore', () => {
		expect([940, 1500, 41_200, 99_700, 120_000, 9_990_000].map(shortRupees)).toEqual(['₹940', '₹1.5k', '₹41k', '₹1L', '₹1.2L', '₹1Cr']);
	});
	it('a part of a month says which days; a coming month is marked', () => {
		const b = monthBars([], 'R:2026-11-10:2027-01-31', '2026-12-25');
		expect(b.map((x) => [x.ym, x.days, x.future])).toEqual([['2026-11', '10–30', false], ['2026-12', '', false], ['2027-01', '', true]]);
	});
	it('the period that goes on today', () => {
		expect(['2026-12', '2026-11', 'FY-2026', 'R:2026-12-01:2026-12-24', 'R:2026-12-01:2026-12-25'].map((p) => periodIsNow(p, '2026-12-25'))).toEqual([true, false, fyOf('2026-12-25') === 'FY-2026', false, true]);
	});
});

it('the quick periods end today, and the last financial year is whole', async () => {
	const { quickPeriods } = await import('./insights.ts');
	expect(quickPeriods('2026-03-01')).toEqual([['Last 30 days', '2026-01-31', '2026-03-01'], ['Last 90 days', '2025-12-02', '2026-03-01'], ['Last FY', '2024-04-01', '2025-03-31']]);
});
