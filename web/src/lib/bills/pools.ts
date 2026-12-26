// The cards that share one credit limit. A bank can give two cards one limit and a third card its own, and
// SBI gives each card its own, so the widget's rule (all cards of a bank, or none) is not enough here.
/* eslint-disable @typescript-eslint/no-explicit-any */
import * as M from '#lib/model/widget.js';

const same = (a: any, b: any) =>
	a.bank === b.bank && a.bank !== 'SBI' && a.credit_limit_total === b.credit_limit_total && (a.available_limit ?? '') === (b.available_limit ?? '');

/** One entry for each limit, as `M.creditLimitPools` gives it; `over`: owed above the limit. */
export function limitPools(cards: any[]): any[] {
	const groups: any[][] = [];
	for (const c of cards) {
		if (!c?.credit_limit_total) continue;
		const g = groups.find((g) => same(g[0], c));
		if (g) g.push(c);
		else groups.push([c]);
	}
	return groups.flatMap((g) =>
		M.creditLimitPools(g).map((p: any) => ({
			...p,
			key: g.map((c) => c.accountId).join('+'),
			label: groups.filter((o) => o[0].bank === g[0].bank).length > 1 ? `${p.bank} ••${g[0].last4}` : p.label,
			over: Math.max(0, -p.available)
		}))
	);
}

/** Two banks can have cards with the same last four digits. */
export const cardKey = (c: any) => `${c.bank}:${c.last4}`;
