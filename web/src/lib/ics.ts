// A calendar file (.ics) of recurring payments (repeating events) and card
// bill due days. Made in the browser; the user imports it into a calendar.
// Amounts go into the event text only when amounts are shown on this device.

import { amountsHidden, inr } from './money.ts';

export type IcsSeries = { id: string; name: string; amount_minor: number; cadence: string; start_on: string; ended_on: string | null };
export type IcsDue = { id: string; title: string; on: string; amount_minor: number };

const RRULE: Record<string, string> = { weekly: 'FREQ=WEEKLY', monthly: 'FREQ=MONTHLY', quarterly: 'FREQ=MONTHLY;INTERVAL=3', yearly: 'FREQ=YEARLY' };

const day = (iso: string) => iso.replaceAll('-', '');
function esc(s: string): string {
	return s.replace(/\\/g, '\\\\').replace(/;/g, '\;').replace(/,/g, '\\,').replace(/\n/g, '\\n');
}
function next(iso: string): string {
	const d = new Date(iso + 'T00:00:00Z');
	d.setUTCDate(d.getUTCDate() + 1);
	return d.toISOString().slice(0, 10);
}

export function toIcs(series: IcsSeries[], dues: IcsDue[]): string {
	const stamp = new Date().toISOString().replace(/[-:]/g, '').replace(/\.\d+/, '');
	const ev = (uid: string, on: string, title: string, extra: string[] = []) => [
		'BEGIN:VEVENT',
		`UID:${uid}@pennywise`,
		`DTSTAMP:${stamp}`,
		`DTSTART;VALUE=DATE:${day(on)}`,
		`DTEND;VALUE=DATE:${day(next(on))}`,
		`SUMMARY:${esc(title)}`,
		...extra,
		'BEGIN:VALARM',
		'ACTION:DISPLAY',
		`DESCRIPTION:${esc(title)}`,
		'TRIGGER:-P1D',
		'END:VALARM',
		'END:VEVENT'
	];
	const amt = (m: number) => (amountsHidden ? '' : ` · ${inr(Math.abs(m))}`);
	const lines = ['BEGIN:VCALENDAR', 'VERSION:2.0', 'PRODID:-//Pennywise//Recurring//EN', 'CALSCALE:GREGORIAN', 'X-WR-CALNAME:Pennywise payments'];
	for (const s of series) {
		const rule = RRULE[s.cadence];
		if (!rule) continue;
		const until = s.ended_on ? `;UNTIL=${day(s.ended_on)}` : '';
		// A 31st falls on the last day of shorter months (as in Pennywise); a
		// calendar would skip those months.
		// The 31st: the last day of short months. Yearly needs its month too,
		// or BYMONTHDAY=-1 alone repeats every month.
		const m31 = s.start_on.endsWith('-31');
		const last =
			m31 && (s.cadence === 'monthly' || s.cadence === 'quarterly')
				? ';BYMONTHDAY=-1'
				: m31 && s.cadence === 'yearly'
					? `;BYMONTH=${Number(s.start_on.slice(5, 7))};BYMONTHDAY=-1`
					: '';
		lines.push(...ev(`rec-${s.id}`, s.start_on, `${s.name}${amt(s.amount_minor)}`, [`RRULE:${rule}${last}${until}`]));
	}
	for (const d of dues) lines.push(...ev(`due-${d.id}`, d.on, `${d.title}${amt(d.amount_minor)}`));
	lines.push('END:VCALENDAR');
	return lines.join('\r\n') + '\r\n';
}

export function downloadIcs(text: string) {
	const url = URL.createObjectURL(new Blob([text], { type: 'text/calendar;charset=utf-8' }));
	const a = Object.assign(document.createElement('a'), { href: url, download: 'pennywise-payments.ics' });
	document.body.append(a);
	a.click();
	a.remove();
	setTimeout(() => URL.revokeObjectURL(url), 1000);
}
