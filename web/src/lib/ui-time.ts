// How long the app takes for a tap, a new page and an answer of the server, on the device that is in use.
// It goes to the server's own log, and a flame graph is made of it there. Only names of the app go
// out: the pattern of a page, the kind of button, the route. Never a text of the screen, an id or an amount.
import { p2 } from '#lib/p2/client.ts';

export type Part = { page: string; doing: string; what: string; ms: number };
const EVERY = 30_000, MOST = 40;
let page = '/', doing = 'open the page', at = 0;
const sums = new Map<string, Part>();

/** Ids and values out of an address: "/api/v1/views/txns/0a1b?q=x" is "views/txns/:id". */
export function route(address: string): string {
	const p = new URL(address, 'http://x').pathname.replace(/^\/api\/v1\//, '');
	return p.split('/').map((s) => (/^[a-z][a-z_-]{0,23}$/.test(s) ? s : ':id')).slice(0, 5).join('/');
}
/** "button.row" of what was tapped: the part of the app, never its words. */
export function nameOf(el: Element | null): string {
	const b = el?.closest('button, a, input, select, summary, [role=button]') ?? el;
	if (!b) return 'page';
	const c = [...b.classList].find((x) => /^[a-z][a-z-]{0,19}$/.test(x) && !x.startsWith('svelte-'));
	return b.tagName.toLowerCase().replace(/[^a-z]/g, '') + (c ? '.' + c : '');
}
export function add(what: string, ms: number) {
	if (!(ms >= 1)) return;
	const d = performance.now() - at < 5000 ? doing : 'in the background';
	const k = `${page}|${d}|${what}`;
	const was = sums.get(k);
	if (was) was.ms += ms;
	else if (sums.size < 200) sums.set(k, { page, doing: d, what, ms });
}
/** The most expensive parts since the last time; the rest is forgotten. */
export function take(): Part[] {
	const out = [...sums.values()].sort((a, b) => b.ms - a.ms).slice(0, MOST).map((p) => ({ ...p, ms: Math.min(600_000, Math.round(p.ms)) }));
	sums.clear();
	return out;
}
export function onPage(id: string | null | undefined) {
	page = id || '/';
	doing = 'open the page';
	at = performance.now();
	const from = at;
	// Two frames later the new page is on the screen.
	requestAnimationFrame(() => requestAnimationFrame(() => add('until it shows', performance.now() - from)));
}
/** Starts once, after the login. `open`: may it send now? */
export function start(open: () => boolean) {
	if (typeof PerformanceObserver === 'undefined') return;
	addEventListener('pointerup', (e) => ([doing, at] = ['tap ' + nameOf(e.target as Element | null), performance.now()]), { capture: true, passive: true });
	addEventListener('scroll', () => { if (performance.now() - at > 300) [doing, at] = ['scroll', performance.now()]; }, { capture: true, passive: true });
	const watch = (type: string, f: (e: any) => void) => {
		try {
			new PerformanceObserver((l) => l.getEntries().forEach(f)).observe({ type, buffered: false } as PerformanceObserverInit);
		} catch {
			/* this browser does not measure it */
		}
	};
	const frames = PerformanceObserver.supportedEntryTypes?.includes('long-animation-frame');
	if (frames)
		watch('long-animation-frame', (e) => {
			const end = e.startTime + e.duration;
			const layout = e.styleAndLayoutStart ? end - e.styleAndLayoutStart : 0;
			add('script', e.duration - layout);
			add('layout and paint', layout);
		});
	else watch('longtask', (e) => add('script', e.duration));
	watch('resource', (e) => {
		if (!e.name.includes('/api/v1/') || e.name.includes('/changes') || e.name.includes('/auth/uitime')) return;
		add('wait for ' + route(e.name), e.duration);
	});
	const send = () => {
		if (!open() || !sums.size) return;
		void p2('/auth/uitime', { body: { parts: take() }, keepalive: true }).catch(() => undefined);
	};
	setInterval(send, EVERY);
}
