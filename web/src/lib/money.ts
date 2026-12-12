// Display only. Amounts are integer paise from the server; the server parses
// what the user types (pennywise_core::money), so no money maths lives here.

const full = new Intl.NumberFormat('en-IN', {
	style: 'currency',
	currency: 'INR',
	minimumFractionDigits: 2,
	maximumFractionDigits: 2
});
const whole = new Intl.NumberFormat('en-IN', {
	style: 'currency',
	currency: 'INR',
	minimumFractionDigits: 0,
	maximumFractionDigits: 0
});

// "Hide amounts" (per device): every amount shows as ₹•••. Changing it
// reloads the page, so this is read once.
const HIDE_KEY = 'pw-hide-amounts';
export const amountsHidden: boolean = (() => {
	try {
		return globalThis.localStorage?.getItem(HIDE_KEY) === '1';
	} catch {
		return false;
	}
})();
export function setAmountsHidden(on: boolean) {
	localStorage.setItem(HIDE_KEY, on ? '1' : '0');
	location.reload();
}

/** ₹1,23,456.78 (or ₹1,23,456 when there are no paise and `short` is set). */
export function inr(minor: number, opts: { short?: boolean; sign?: boolean } = {}): string {
	if (amountsHidden) return (minor < 0 ? '−' : opts.sign && minor > 0 ? '+' : '') + '₹•••';
	const abs = Math.abs(minor);
	const f = opts.short && abs % 100 === 0 ? whole : full;
	const text = f.format(abs / 100);
	if (minor < 0) return '−' + text;
	if (opts.sign && minor > 0) return '+' + text;
	return text;
}

/** Plain text for an input: 1234.5 → "1234.50". */
export function plain(minor: number): string {
	const abs = Math.abs(minor);
	return `${Math.floor(abs / 100)}.${String(abs % 100).padStart(2, '0')}`;
}
