// The words of one kept fetch.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { moment } from '#lib/format.ts';

/** How long it took: "48 s", "3 min 20 s". */
export function tookText(l: any): string {
	const s = Math.max(0, Math.round((Date.parse(l.finished_at) - Date.parse(l.started_at)) / 1000)) || 0;
	return s < 60 ? `${s} s` : `${Math.floor(s / 60)} min${s % 60 ? ` ${s % 60} s` : ''}`;
}
/** The whole record as text, to send to somebody who helps. */
export const logText = (l: any): string =>
	[
		`${l.full ? 'All history' : 'New only'} · ${l.outcome} · ${moment(l.started_at)} · ${tookText(l)}`,
		l.error && `Error: ${l.error}`,
		...(l.result?.accounts ?? []).map((a: any) => `${a.name}: ${a.read} read · ${a.new} new · ${a.already_saved} saved before · ${a.held} held${a.from ? ` · ${a.from} to ${a.to}` : ''}${a.skipped ? ' · skipped (page empty)' : ''}`),
		...(l.warnings ?? []).map((w: string) => `Warning: ${w}`),
		...(l.steps ?? [])
	].filter(Boolean).join('\n');

/** One payment as the bank sent it in a fetch. */
export type FetchLine = { account: string; on: string; text: string; amount_minor: number; balance_minor: number | null; txn_id: string | null; state: 'new' | 'saved' | 'held'; hidden: boolean };
export const LINE_WORDS = { new: 'New', saved: 'Already saved', held: 'To check' } as const;
export function countLines(lines: FetchLine[]) {
	const n = { new: 0, saved: 0, held: 0 };
	for (const l of lines) n[l.state]++;
	return n;
}
/** The payments by account, in the order they came. */
export function groupLines(lines: FetchLine[]): { account: string; lines: FetchLine[] }[] {
	const by = new Map<string, FetchLine[]>();
	for (const l of lines) by.set(l.account, [...(by.get(l.account) ?? []), l]);
	return [...by].map(([account, lines]) => ({ account, lines }));
}
