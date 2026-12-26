// The credit limits of the cards. A bank can give two cards one limit and a third card its own, and SBI
// gives each card its own, so the widget's rule (all cards of a bank, or none) is not enough here. Two banks
// can also have cards with the same last four digits, so here a card is known by its account.
/* eslint-disable @typescript-eslint/no-explicit-any */
import * as M from '#lib/model/widget.js';

const num = (s: any) => Number(M.parseCurrencyString(s ?? '')) || 0;

/** Cards of one bank with the same limit: is it one limit, or one for each? What is used of an own limit
 *  is what that card owes; what is used of a shared limit is what all of them owe. */
function shared(cards: any[]): boolean {
	if (cards[0].bank === 'SBI') return false;
	const limit = num(cards[0].credit_limit_total);
	const owed = (c: any) => Math.max(0, num(c.total_outstanding));
	const all = cards.reduce((n, c) => n + owed(c), 0);
	const said = cards.filter((c) => c.available_limit).map((c) => ({ rest: num(c.available_limit), owed: owed(c) }));
	const near = (c: any, sum: number) => Math.abs(limit - c.rest - sum) <= limit * 0.01;
	const fits = (of: (c: any) => number) => said.every((c) => near(c, of(c)));
	if (fits(() => all)) return true;
	if (fits((c) => c.owed)) return false;
	// The other card's page is older: the newer one counts what both owe.
	if (said.some((c) => near(c, all) && !near(c, c.owed))) return true;
	// Neither: a spend waits, or a bill is paid since. One limit has one rest, but for the hours between.
	const rests = said.map((c) => c.rest);
	return Math.max(...rests) - Math.min(...rests) <= limit * 0.1;
}

/** The limit of a card whose bank shows only what is left of it (SBI): that and what is owed, up to the next
 *  whole thousand, because a payment that waits is taken off the rest and is not owed yet. In paise. */
export function limitFromRest(available: number | null | undefined, owed: number | null | undefined): number | null {
	// Both from the same page: what is owed now can be less since then, and the rest is not renewed with it.
	if (available == null || available < 0 || owed == null) return null;
	const sum = available + Math.max(0, owed);
	return sum > 0 ? Math.ceil(sum / 100_000) * 100_000 : null;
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
