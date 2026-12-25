// How a recurring payment reads. A bill is paid, a salary comes in.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { M } from '#lib/store.svelte.ts';

export const EVERY: [string, string][] = [['weekly', 'Week'], ['monthly', 'Month'], ['quarterly', '3 months'], ['yearly', 'Year']];
export const everyWord = (cadence: string) => ({ weekly: 'every week', monthly: 'every month', quarterly: 'every 3 months', yearly: 'every year' })[cadence] ?? '';
const day = (d: string | null) => (d ? M.formatDate(d) : '');
const inDays = (n: number) => (n <= 0 ? 'today' : n === 1 ? 'tomorrow' : `in ${n} days`);

export type Group = 'late' | 'soon' | 'done' | 'ended';
export const groupOf = (s: any): Group => (!s.active || s.state === 'ended' ? 'ended' : s.state === 'late' ? 'late' : s.state === 'paid' ? 'done' : 'soon');

/** The state of a series in one line. */
export function stateLine(s: any): string {
	const g = groupOf(s);
	if (g === 'ended') return s.lastPaid ? `Ended · last ${day(s.lastPaid)}` : 'Ended';
	if (g === 'late') return s.out ? `Not seen in the bank · was due ${day(s.dueOn)}` : `Not come in · expected ${day(s.dueOn)}`;
	if (g === 'done') return `${s.out ? 'Paid' : 'Came in'} ${day(s.paidOn)} · next ${day(s.nextOn)}`;
	return `${s.out ? 'Due' : 'Expected'} ${inDays(s.inDays)} · ${day(s.next)}`;
}
/** Money out per month of all that goes on. */
export const monthly = (list: any[]) => list.filter((s) => s.out && groupOf(s) !== 'ended').reduce((n, s) => n + s.perMonth, 0);
