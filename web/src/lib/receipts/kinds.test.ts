import { describe, expect, it } from 'vitest';
import { kindLine, kindOf, kindTitle, mainBill, monthName, needsLink, noDashboard, slotOf, spaced } from './kinds.ts';
import { joinCandidates, linkCandidates, stateMark, takenFor } from './bill-list.ts';

const bill = { id: 'b', kind: 'bill', items: [{ description: 'Dal' }] };
const note = { id: 'u', kind: 'upi', items: [], merchant: 'Demo Shop' };
const item = { ...note, id: 'i', items: [{ description: '1kg chicken' }] };
const dash = { id: 'p', kind: 'petrol', items: [], state: 'unmatched', trip: { trip_tenths: 1577 } };

describe('kinds of bill photos', () => {
	it('an old bill, or a kind this version does not know, is a shop bill', () => {
		expect(kindOf({}).id).toBe('bill');
		expect(kindOf({ kind: 'boat' }).id).toBe('bill');
	});
	it('the slip of a pump has its own name, and a photo with no dashboard says so', () => {
		expect([kindOf({ kind: 'bill', fuel: {} }).label, kindOf(bill).label, kindOf({ kind: 'bill', fuel: {} }).id]).toEqual(['Petrol bill', 'Shop bill', 'bill']);
		const empty = { ...dash, trip: { trip_tenths: null, time: '12:21' } };
		expect([noDashboard(empty), noDashboard(dash), noDashboard({ ...empty, scanning: true }), noDashboard(bill)]).toEqual([true, false, false, false]);
		expect(kindLine(empty)).toBe('No dashboard was found in this photo');
	});
	it('the shop bill leads a payment; a dashboard never does', () => {
		expect(mainBill([dash, item, bill])).toBe(bill);
		expect(mainBill([dash, item])).toBe(item);
		expect(mainBill([dash, note])).toBeNull();
		expect(slotOf({ kind: 'movie' })).toBe('bill');
	});
	it('a dashboard or a salary slip waits without being counted, until the app asks', () => {
		expect(needsLink(dash)).toBe(false);
		expect(needsLink({ ...dash, suggestedTxn: 't' })).toBe(true);
		expect(needsLink({ ...bill, state: 'unmatched' })).toBe(true);
		expect(stateMark(dash)).toMatchObject({ label: 'Waiting', tone: 'muted' });
	});
	it('a UPI screen leaves room for the bill of the same payment', () => {
		expect([...takenFor(bill, { t: [item] })]).toEqual([]);
		expect([...takenFor({ ...note, id: 'z' }, { t: [item] })]).toEqual(['t']);
	});
	it('a salary slip is offered money in only', () => {
		const txns = [{ id: 'in', amount: 100, date: '2026-12-01' }, { id: 'out', amount: -100, date: '2026-12-01' }];
		const ids = (r: any) => linkCandidates({ ...r, total: 100, date: '2026-12-01' }, txns, new Set(), '2026-12-26').exact.map((c) => c.t.id);
		expect(ids({ kind: 'salary' })).toEqual(['in']);
		expect(ids(bill)).toEqual(['out']);
	});
	it('only shop bills join', () => {
		expect(joinCandidates({ ...bill, date: '2026-12-01' }, [dash, item, { ...bill, id: 'c' }]).map((x) => x.id)).toEqual(['c']);
	});
	it('titles and lines say what it is', () => {
		expect(kindTitle({ kind: 'train', ticket: { from: 'A', to: 'B' } })).toBe('A – B');
		expect(kindTitle(note)).toBe('To Demo Shop');
		expect(kindLine(dash)).toBe('Trip meter 157.7 km');
		expect(monthName('2026-11')).toBe('November 2026');
		expect(monthName(null)).toBe('');
		expect(spaced('000011112222')).toBe('0000 1111 2222');
	});
});
