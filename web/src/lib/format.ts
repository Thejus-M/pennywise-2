// Days and times, one way on every page, always in local time: 29-Dec, 29-Dec-25 and 20:15, no other order.
import { parseDay } from './model/widget.js';
const MON = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
const MONTH = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
const WEEK = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];
const two = (n: number) => String(n).padStart(2, '0');

/** A plain date is a local day; a moment is moved to local time. */
function local(v: string | Date): Date {
	if (v instanceof Date) return v;
	return /^\d{4}-\d{2}-\d{2}$/.test(v) ? new Date(Number(v.slice(0, 4)), Number(v.slice(5, 7)) - 1, Number(v.slice(8, 10))) : new Date(v);
}
/** The local day of a moment, as 2026-12-23. */
export function isoDay(v: string | Date): string {
	const d = local(v);
	return Number.isNaN(d.getTime()) ? '' : `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`;
}
/** "18-Dec", or "18-Dec-25" when it is not this year. Text that is no date comes back as it is. */
export function day(v: string, now = new Date()): string {
	const d = local(v);
	if (Number.isNaN(d.getTime())) return v;
	const s = `${two(d.getDate())}-${MON[d.getMonth()]}`;
	return d.getFullYear() === now.getFullYear() ? s : `${s}-${two(d.getFullYear() % 100)}`;
}
/** "Today · Wednesday, 23-Dec". */
export function dayLong(v: string, now = new Date()): string {
	const d = local(v);
	if (Number.isNaN(d.getTime())) return v;
	const ago = Math.round((local(isoDay(now)).getTime() - local(isoDay(d)).getTime()) / 86_400_000);
	const name = ago === 0 ? 'Today · ' : ago === 1 ? 'Yesterday · ' : '';
	return `${name}${WEEK[d.getDay()]}, ${day(isoDay(d), now)}`;
}
/** "22:41". */
export function time(v: string | Date): string {
	const d = local(v);
	return Number.isNaN(d.getTime()) ? '' : `${two(d.getHours())}:${two(d.getMinutes())}`;
}
/** "18-Dec 22:41". */
export function moment(v: string, now = new Date()): string {
	return Number.isNaN(local(v).getTime()) ? v : `${day(isoDay(v), now)} ${time(v)}`;
}
/** "04-Dec", or "04-Dec-26" when the year is asked for: a range has it at its end, "12-Dec – 18-Dec-26". */
export function dayWords(v: string | Date, year = false): string {
	const d = local(v);
	return `${two(d.getDate())}-${MON[d.getMonth()]}${year ? '-' + two(d.getFullYear() % 100) : ''}`;
}
/** A day in a field, always with its year: "29-Dec-26". */
export const dayField = (v: string): string => (v ? dayWords(v, true) : '');
/** What a person types for a day ("29-12-26", "29-Dec", "29/12") as 2026-12-29; '' when it is no day. */
export function readDay(text: string, now = new Date(), ahead = false): string {
	const d = parseDay(text, isoDay(now));
	// No year typed: the nearest such day ("02-Jan" on 29-Dec is next week), or with `ahead` the next one.
	if (!d || !/^\s*\d{1,2}[-/. ]?(\d{1,2}|[a-z]+)\s*$/i.test(text)) return d;
	const today = local(isoDay(now)).getTime();
	const near = [-1, 0, 1]
		.map((n) => parseDay(`${d.slice(8)}-${d.slice(5, 7)}-${now.getFullYear() + n}`, isoDay(now)))
		.filter((v) => v && (!ahead || local(v).getTime() >= today))
		.sort((a, b) => Math.abs(local(a).getTime() - today) - Math.abs(local(b).getTime() - today));
	return near[0] ?? d;
}
/** What a person types for a time ("20:15", "2015", "8.15 pm") as "20:15"; '' when it is no time. */
export function readTime(text: string): string {
	const m = /^(\d{1,2})[:. ]?(\d{2})(?::\d{2})?\s*([ap])?\.?(?:m\.?)?$/i.exec(text.trim());
	if (!m) return '';
	let h = Number(m[1]);
	if (m[3]) {
		if (h < 1 || h > 12) return '';
		h = (h % 12) + (m[3].toLowerCase() === 'p' ? 12 : 0);
	}
	return h > 23 || Number(m[2]) > 59 ? '' : `${two(h)}:${m[2]}`;
}
/** "December" of 2026-12 or of a day in it; `short`: "Dec". */
export function monthOf(v: string, short = false): string {
	return (short ? MON : MONTH)[Number(v.slice(5, 7)) - 1] ?? '';
}

/** "1,23,456.70": the exact amount, always with its paise, no sign. */
export function grouped(n: number, digits = 2): string {
	const [int, part] = Math.abs(Number(n) || 0).toFixed(digits).split('.');
	const rest = int.slice(0, -3);
	return (rest ? rest.replace(/\B(?=(\d{2})+$)/g, ',') + ',' : '') + int.slice(-3) + (part ? '.' + part : '');
}
export const rupees = (n: number) => '₹' + grouped(n);
/** The same with its sign below zero: "−₹90.50". */
export const money = (n: number) => (Math.round((Number(n) || 0) * 100) < 0 ? '−' : '') + rupees(n);
