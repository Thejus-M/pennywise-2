// Local dates as YYYY-MM-DD strings (DATA-MODEL R4): the user's own calendar.

const pad = (n: number) => String(n).padStart(2, '0');

export function today(): string {
	return daysAgo(0);
}

/** The local date n days before today, as YYYY-MM-DD. */
export function daysAgo(n: number): string {
	const d = new Date();
	d.setDate(d.getDate() - n);
	return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

export function thisMonth(): string {
	return today().slice(0, 7);
}

export function addMonths(month: string, n: number): string {
	const [y, m] = month.split('-').map(Number);
	const d = new Date(y, m - 1 + n, 1);
	return `${d.getFullYear()}-${pad(d.getMonth() + 1)}`;
}

function parts(day: string): Date {
	const [y, m, d] = day.split('-').map(Number);
	return new Date(y, m - 1, d);
}

export function monthLabel(month: string): string {
	return parts(month + '-01').toLocaleDateString('en-IN', { month: 'long', year: 'numeric' });
}

export function dayLabel(day: string): string {
	const t = today();
	if (day === t) return 'Today';
	const y = parts(t);
	y.setDate(y.getDate() - 1);
	if (day === `${y.getFullYear()}-${pad(y.getMonth() + 1)}-${pad(y.getDate())}`) return 'Yesterday';
	const d = parts(day);
	const sameYear = d.getFullYear() === new Date().getFullYear();
	return d.toLocaleDateString('en-IN', {
		weekday: 'short',
		day: 'numeric',
		month: 'short',
		year: sameYear ? undefined : 'numeric'
	});
}

export function timeAgo(iso: string): string {
	const s = (Date.now() - new Date(iso).getTime()) / 1000;
	if (s < 60) return 'just now';
	if (s < 3600) return `${Math.floor(s / 60)} min ago`;
	if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
	return new Date(iso).toLocaleString('en-IN', { day: 'numeric', month: 'short', hour: 'numeric', minute: '2-digit' });
}
