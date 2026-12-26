// How a round of bank fetches reads: the steps, the line of a bank, the title of the card.
import type { Fetching } from '#lib/p2/bridge.ts';

export const STEPS = ['Log in', 'Read', 'Save'];
export const over = (f: Fetching) => f.stage === 'done' || f.stage === 'error' || f.stage === 'cancelled';
export const needsYou = (f: Fetching) => f.stage === 'otp-needed' || f.stage === 'qr-ready';
/** The step it is at: 0 the login, 1 the reading, 2 the saving (and the log out before it), 3 all done. */
export const stepOf = (f: Fetching) => (f.stage === 'done' ? 3 : f.stage === 'saving' || f.stage === 'logout' ? 2 : f.loggedIn ? 1 : 0);

const many = (n: number, one: string) => `${n} ${one}${n === 1 ? '' : 's'}`;

export function rowLine(f: Fetching): string {
	if (f.stage === 'waiting') return 'Waits until the server has memory for one more browser';
	if (f.stage === 'qr-ready') return 'Scan the code with the app of the bank';
	if (f.stage === 'otp-needed') return f.ask?.kind === 'otp' ? 'Needs the code from your SMS' : 'Asks you something';
	if (f.stage === 'cancelled') return 'Stopped. Nothing was saved.';
	if (f.stage !== 'done') return f.message || 'Starting…';
	const r = f.result ?? {};
	const held = r.held ? ` · ${r.held} to look at` : '';
	return (r.added ? many(r.added, 'new payment') : 'Nothing new') + (r.matched ? ` · ${r.matched} saved before` : '') + held;
}

export function roundTitle(rows: Fetching[], label: (f: Fetching) => string): { head: string; sub: string } {
	const names = (l: Fetching[]) => l.map(label).join(', ');
	const ask = rows.find(needsYou);
	const open = rows.filter((f) => !over(f));
	const bad = rows.filter((f) => f.stage === 'error');
	const done = rows.length - open.length;
	if (ask) return { head: `${label(ask)} needs you`, sub: rowLine(ask) };
	if (open.length) {
		const read = open.filter((f) => f.stage !== 'waiting');
		return { head: `Fetching ${names(read.length ? read : open)}`, sub: rows.length > 1 ? `${done} of ${rows.length} banks done` : rowLine(open[0]) };
	}
	const added = rows.reduce((n, f) => n + (f.result?.added ?? 0), 0);
	if (rows.length && rows.every((f) => f.stage === 'cancelled')) return { head: 'Fetch stopped', sub: '' };
	if (bad.length === rows.length) return { head: `${names(bad)} did not finish`, sub: rows.length === 1 ? (bad[0]?.message ?? '') : 'Nothing was saved.' };
	return { head: added ? many(added, 'new payment') : 'No new payments', sub: bad.length ? `${names(bad)} did not finish` : rows.length > 1 ? `${many(rows.length, 'bank')} read` : '' };
}
