// Days and times, one way on every page, always in local time.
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
/** "18 Dec", with the year when asked: for a range, "12 – 18 Dec". */
export function dayWords(v: string | Date, year = false): string {
	const d = local(v);
	return `${d.getDate()} ${MON[d.getMonth()]}${year ? ' ' + d.getFullYear() : ''}`;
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
