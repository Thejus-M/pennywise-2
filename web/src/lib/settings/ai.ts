// The times of the local model, in words.
import { dayWords, time } from '#lib/format.ts';

export type Row = { at: string; job: string; model: string; seconds: number; load_s: number | null; prompt_s: number | null; answer_s: number | null; prompt_tokens: number | null; answer_tokens: number | null; ok: boolean; bill_id: string | null; merchant: string | null; /** Seconds of waiting for the home server. */ wait_s?: number | null; /** Why this computer answered. */ why?: string | null; /** The answer itself. */ said?: string | null };
export type Job = { job: string; model: string; n: number; usual_s: number; longest_s: number; all_s: number; failed: number };
export type Times = { rows: Row[]; jobs: Job[]; total: number };

const NAMES: Record<string, string> = {
	read: 'Read a bill photo',
	retry: 'Asked again',
	kind: 'Kind of photo',
	display: 'Found the dashboard display',
	classify: 'Categories of a bill',
	same: 'Same bill or not',
	guess: 'Categories of payments'
};
/** Why it was not the home server, in words. */
export const WHY: Record<string, string> = { away: 'It did not answer', busy: 'It was busy with another job', blind: 'Its model sees no photos', long: 'Too long for it', failed: 'It stopped in the middle', unusable: 'Its answer was no use' };
/** JSON over several lines is easier to read; a cut one stays as it is. */
export function tidy(s: string): string {
	try {
		return JSON.stringify(JSON.parse(s), null, 1);
	} catch {
		return s;
	}
}
export const jobName = (job: string): string => NAMES[job] ?? job;

/** 4.2 s, 38 s, 6 min 25 s, 1 h 4 min. */
export function took(s: number): string {
	if (s < 9.95) return `${s.toFixed(1)} s`;
	const n = Math.round(s);
	if (n < 60) return `${n} s`;
	if (n < 3600) return n % 60 ? `${Math.floor(n / 60)} min ${n % 60} s` : `${n / 60} min`;
	const m = Math.round(n / 60);
	return m % 60 ? `${Math.floor(m / 60)} h ${m % 60} min` : `${m / 60} h`;
}

/** The rows under their day, newest first, as they come. */
export function byDay(rows: Row[]): { day: string; rows: { r: Row; i: number; time: string }[] }[] {
	const out: { day: string; rows: { r: Row; i: number; time: string }[] }[] = [];
	rows.forEach((r, i) => {
		const day = dayWords(r.at, true);
		if (out.at(-1)?.day !== day) out.push({ day, rows: [] });
		out.at(-1)!.rows.push({ r, i, time: time(r.at) });
	});
	return out;
}
