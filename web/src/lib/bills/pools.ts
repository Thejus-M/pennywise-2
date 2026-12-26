// The credit limits of the cards. A bank can give two cards one limit and a third card its own, and SBI
// gives each card its own, so the widget's rule (all cards of a bank, or none) is not enough here. Two banks
// can also have cards with the same last four digits, so here a card is known by its account.
/* eslint-disable @typescript-eslint/no-explicit-any */
import * as M from '#lib/model/widget.js';

const num = (s: any) => Number(M.parseCurrencyString(s ?? '')) || 0;

/** Cards of one bank with the same limit: is it one limit, or one for each? What is used of a shared
 *  limit is what all of them owe; what is used of an own limit is what that card owes. */
function shared(cards: any[]): boolean {
	if (cards[0].bank === 'SBI') return false;
	const limit = num(cards[0].credit_limit_total);
	const near = (a: number, b: number) => Math.abs(a - b) <= limit * 0.01;
	const said = cards.filter((c) => c.available_limit);
	const owed = (l: any[]) => l.reduce((n, c) => n + Math.max(0, num(c.total_outstanding)), 0);
	if (!said.length || said.some((c) => near(limit - num(c.available_limit), owed(cards)))) return true;
	return !said.every((c) => near(limit - num(c.available_limit), owed([c])));
}

function groups(cards: any[]): any[][] {
	const equal: any[][] = [];
	for (const c of cards) {
		if (!c?.credit_limit_total) continue;
		const g = equal.find((g) => g[0].bank === c.bank && num(g[0].credit_limit_total) === num(c.credit_limit_total));
		if (g) g.push(c);
		else equal.push([c]);
	}
	return equal.flatMap((g) => (g.length < 2 || shared(g) ? [g] : g.map((c) => [c])));
}

/** Everything as `M.creditLimitTotal` gives it, with `accountId` on each card, and for each limit its `key`
 *  and `over`: what is owed above it. */
export function limitTotal(cards: any[]): any {
	const all = groups(cards);
	// The widget's code tells cards apart by `last4`: it gets the account there.
	const pools = all.flatMap((g) =>
		M.creditLimitPools(g.map((c) => ({ ...c, last4: c.accountId }))).map((p: any) => ({ ...p, key: g.map((c) => c.accountId).join('+'), label: p.bank, over: Math.max(0, -p.available) }))
	);
	const digits = new Map(cards.map((c) => [c?.accountId, c?.last4]));
	const named = (x: any) => ({ ...x, accountId: x.last4, last4: digits.get(x.last4) });
	const total = M.creditLimitTotal(pools);
	return { ...total, cards: total.cards.map(named), pools: pools.map((p: any) => ({ ...p, members: p.members.map(named), segments: p.segments.map(named) })) };
}
