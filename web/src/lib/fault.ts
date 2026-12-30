import { p2 } from '#lib/p2/client.ts';

/** A page fault, made safe for the server's log: no digit (so no amount, date or account number), only plain signs. */
export function faultText(e: unknown): string {
	const m = e instanceof Error ? `${e.name}: ${e.message}` : String(e ?? 'unknown');
	return m.replace(/[0-9]+/g, '#').replace(/[^A-Za-z #'"().,:;_\-/[\]{}<>=?!]/g, ' ').replace(/\s+/g, ' ').trim().slice(0, 160) || 'unknown';
}

let sent = 0;
/** Tell the server's log about a fault of the page: a phone has no console. At most five a page load. */
export function report(e: unknown) {
	// The browser's own harmless warning: not a fault, and it would use up the five.
	if (/ResizeObserver loop/.test(faultText(e))) return;
	if (sent >= 5) return;
	sent++;
	void p2('/auth/trouble', { body: { step: 'page fault', name: faultText(e) } }).catch(() => undefined);
}
