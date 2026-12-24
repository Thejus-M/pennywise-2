// Export the rows the current filter shows as CSV (DI1). Runs in the
// browser; nothing is sent anywhere.

/* eslint-disable @typescript-eslint/no-explicit-any */
import { fyLabel, fyOf } from './insights';

const COLUMNS = ['Date', 'Name', 'Amount (₹)', 'Category', 'Subcategory', 'Account', 'Bank', 'Note', 'Reviewed', 'Transfer', 'Bank text', 'Id'];

/** One CSV field: quoted when it holds a comma, quote or line break. Text
 *  that a spreadsheet would read as a formula gets a leading apostrophe. */
export function csvField(v: unknown): string {
	if (v === null || v === undefined) return '';
	if (typeof v === 'number') return v.toFixed(2); // the only numbers are amounts
	let s = String(v);
	if (/^[=+\-@\t\r]/.test(s)) s = "'" + s;
	return /[",\n\r]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
}

export type CsvHelpers = {
	name: (t: any) => string;
	account: (t: any) => string;
	note: (t: any) => string;
};

export function toCsv(rows: any[], h: CsvHelpers): string {
	const lines = [COLUMNS.join(',')];
	for (const t of rows) {
		const leg = !!(t.transferId || t.transferSelf);
		lines.push(
			[
				t.date,
				h.name(t),
				t.amount,
				leg ? '' : t.category || '',
				leg ? '' : t.subcategory || '',
				h.account(t),
				t.bank,
				h.note(t),
				t.tracked ? 'yes' : 'no',
				leg ? 'yes' : 'no',
				t.merchant,
				t.id
			]
				.map(csvField)
				.join(',')
		);
	}
	// A byte-order mark so spreadsheet apps read ₹ and names as UTF-8.
	return '﻿' + lines.join('\r\n') + '\r\n';
}

/** "pennywise-FY26-27-2026-11-21.csv": the FY of the newest row shown. */
export function csvFileName(rows: any[], today: string): string {
	const newest = rows.reduce((m: string, t: any) => (t.date > m ? t.date : m), '') || today;
	return `pennywise-${fyLabel(fyOf(newest)).replace(' ', '')}-${today}.csv`;
}

export function download(text: string, name: string) {
	const url = URL.createObjectURL(new Blob([text], { type: 'text/csv;charset=utf-8' }));
	const a = document.createElement('a');
	a.href = url;
	a.download = name;
	document.body.appendChild(a);
	a.click();
	a.remove();
	setTimeout(() => URL.revokeObjectURL(url), 1000);
}
