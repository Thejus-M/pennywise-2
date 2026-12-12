import { describe, expect, it } from 'vitest';
import { billText, parsePartialJson, readScan } from './scan-stream.ts';

describe('parsePartialJson', () => {
	it('closes open strings and brackets', () => {
		expect(parsePartialJson('{"merchant":"SREE ST')).toEqual({ merchant: 'SREE ST' });
		expect(parsePartialJson('{"items":[{"description":"Rice","amount":120},{"descr')).toEqual({ items: [{ description: 'Rice', amount: 120 }, {}] });
	});
	it('drops a value that is not complete yet', () => {
		expect(parsePartialJson('{"merchant":"A","total":')).toEqual({ merchant: 'A' });
		expect(parsePartialJson('{"merchant":"A","tot')).toEqual({ merchant: 'A' });
	});
	it('gives null for nothing', () => {
		expect(parsePartialJson('')).toBeNull();
		expect(parsePartialJson('hello')).toBeNull();
	});
});

const start = '@@{"event":"start","name":"a.jpg","path":"/x/a.jpg"}';
const done = '@@{"event":"done","name":"a.jpg","path":"/x/a.jpg","ok":true,"merchant":"SREE STORES","total":168}';

describe('readScan', () => {
	it('builds the bill from the streamed tokens', () => {
		const lines = ['$ python -m src.main scan', start, '', '--- a.jpg ---', 'Calling gemma ...', '', '{"merchant":"SR', 'EE STORES","items":[{"description":"Rice","amount":', '120},'];
		const s = readScan(lines);
		expect(s.current?.stage).toBe('model');
		expect(s.current?.bill.merchant).toBe('SREE STORES');
		expect(s.current?.bill.items).toEqual([{ description: 'Rice', qty: null, rate: null, amount: 120 }]);
		expect(s.current!.progress).toBeGreaterThan(0);
		expect(s.current!.progress).toBeLessThan(1);
		expect(s.log.join('\n')).not.toContain('Rice');
	});
	it('marks done and failed photos', () => {
		const s = readScan([start, 'Calling gemma ...', '{"merchant":"SREE STORES","total":168}', done, '@@{"event":"start","name":"b.jpg"}', '@@{"event":"done","name":"b.jpg","ok":false,"error":"no reply"}', '--- results ---']);
		expect(s.photos.map((p) => p.stage)).toEqual(['done', 'failed']);
		expect(s.photos[0].bill.total).toBe(168);
		expect(s.photos[1].error).toBe('no reply');
	});
	it('starts the reply again on a retry note', () => {
		const s = readScan([start, 'Calling gemma ...', '{"merchant":"BAD', '[gemma gave no JSON; asking once more]', '{"merchant":"GOOD"}']);
		expect(s.current?.bill.merchant).toBe('GOOD');
	});
});

describe('billText', () => {
	it('prints a till slip', () => {
		const t = billText({ merchant: 'SHOP', items: [{ description: 'Rice', qty: 2, rate: 60, amount: 120 }], tax: 8, total: 128 }, 30);
		expect(t).toContain('Rice  2 x 60.00');
		expect(t).toMatch(/TOTAL +128\.00/);
	});
});
