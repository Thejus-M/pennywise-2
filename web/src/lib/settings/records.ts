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
