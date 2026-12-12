// Export payments as CSV, in the browser: the file never passes through the
// server or anywhere else. Amounts are rupees with 2 decimals (money out is
// negative), dates are YYYY-MM-DD, so a spreadsheet reads them as numbers.

import { accountName, categoryLabel, type TxnRow } from './ledger.svelte.ts';

const FLOW: Record<string, string> = { transfer: 'Transfer', refund: 'Refund', lent: 'Lent', repaid: 'Paid back', borrowed: 'Borrowed' };

function cell(v: string): string {
	// Quote every text cell; a leading = + - @ would run as a formula in a spreadsheet.
	const safe = /^[=+\-@\t\r]/.test(v) ? `'${v}` : v;
	return `"${safe.replace(/"/g, '""')}"`;
}

export function toCsv(rows: TxnRow[]): string {
	const head = ['Date', 'Account', 'Payee', 'Bank text', 'Amount', 'Category', 'Kind', 'Note', 'Reviewed'];
	const lines = rows.map((r) =>
		[
			r.booked_on,
			cell(accountName(r.account_id)),
			cell(r.payee ?? ''),
			cell(r.text),
			(r.amount_minor / 100).toFixed(2),
			cell(r.category_id ? categoryLabel(r.category_id) : ''),
			cell(r.transfer?.state === 'linked' ? 'Transfer' : r.flow ? (FLOW[r.flow] ?? r.flow) : ''),
			cell(r.note ?? ''),
			r.to_review ? 'no' : 'yes'
		].join(',')
	);
	return '﻿' + [head.join(','), ...lines].join('\r\n') + '\r\n';
}

export function download(name: string, text: string) {
	const url = URL.createObjectURL(new Blob([text], { type: 'text/csv;charset=utf-8' }));
	const a = Object.assign(document.createElement('a'), { href: url, download: name });
	document.body.append(a);
	a.click();
	a.remove();
	setTimeout(() => URL.revokeObjectURL(url), 1000);
}
