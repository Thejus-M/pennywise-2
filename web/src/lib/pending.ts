// Payments Cashew already has but the bank data does not yet (txdb snapshot.bankPending: a bank not
// fetched since that date). They are put into the list on their day, after the real rows, and never
// change a total. Rows are the flattened day groups (M.flattenGroups), newest day first.
/* eslint-disable @typescript-eslint/no-explicit-any */
export function withPending(rows: any[], pending: any[], label: (iso: string) => string): any[] {
	if (!pending?.length) return rows;
	const out = [...rows];
	for (const p of [...pending].sort((a, b) => (a.date < b.date ? 1 : -1))) {
		const row = { ...p, isPending: true, sectionFirst: false };
		// the last row of that day, else the first row of an older day
		let at = -1;
		for (let i = 0; i < out.length; i++) if (out[i].date === p.date) at = i;
		if (at >= 0) {
			out.splice(at + 1, 0, row);
			continue;
		}
		let i = out.findIndex((r) => r.date < p.date);
		if (i < 0) i = out.length;
		out.splice(i, 0, { ...row, sectionFirst: true, sectionLabel: label(p.date), sectionTotal: 0 });
	}
	return out;
}
