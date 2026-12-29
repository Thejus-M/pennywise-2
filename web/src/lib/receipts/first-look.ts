// The words of a first look (lib/read/looks): the same ones in the list, in the bill and in Settings.
import { M } from '#lib/store.svelte.ts';
import { rupees } from '#lib/format.ts';
import type { Look } from '#lib/read/looks.svelte.ts';
import type { Guess } from '#lib/read/guess.ts';

/** "14 Dec 2026 · ₹431.00" */
export const factsOf = (g: Guess | null): string => (g ? [g.date && M.formatDate(g.date), g.total != null && rupees(g.total)].filter(Boolean).join(' · ') : '');
/** `text`: the state while there is nothing to show, or why there is nothing. */
export function lookWords(l: Look | undefined): { text: string; facts: string } {
	if (!l) return { text: '', facts: '' };
	if (l.state === 'wait') return { text: 'Waits for its first look on this device', facts: '' };
	if (l.state === 'read') return { text: 'Reading it on this device…', facts: '' };
	if (l.state === 'none') return { text: `No first look on this device. ${l.why}`, facts: '' };
	return { text: '', facts: factsOf(l.first) };
}
