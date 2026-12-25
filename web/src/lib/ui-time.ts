// How long the app takes for a tap, a new page and an answer of the server, on the device that is in use.
// It goes to the server's own log, and a flame graph is made of it there. Only names of the app go
// out: the pattern of a page, the kind of button, the route. Never a text of the screen, an id or an amount.
import { p2 } from '#lib/p2/client.ts';

export type Part = { page: string; doing: string; what: string; ms: number };
const EVERY = 30_000, MOST = 40;
/** What the user did last: its time starts here. */
type Mark = { at: number; page: string; doing: string };
let marks: Mark[] = [{ at: 0, page: '/', doing: 'open the page' }];
/** One thing that took time. Work on the screen counts before a wait, and a wait before "until it shows". */
type Span = { from: number; to: number; what: string; rank: number; mark: Mark };
let spans: Span[] = [];

/** Ids and values out of an address: "/api/v1/views/txns/0a1b?q=x" is "views/txns/:id". */
export function route(address: string): string {
	const p = new URL(address, 'http://x').pathname.replace(/^\/api\/v1\//, '').replace(/^admin\/users\/[^/]+/, 'admin/users/:id');
	return p.split('/').map((s) => (/^[a-z][a-z_-]{0,23}$/.test(s) ? s : ':id')).slice(0, 5).join('/');
}
/** "button.row" of what was tapped: the part of the app, never its words. */
export function nameOf(el: Element | null): string {
	const b = el?.closest('button, a, input, select, summary, [role=button]') ?? el;
	if (!b) return 'page';
	const c = [...b.classList].find((x) => /^[a-z][a-z-]{0,19}$/.test(x) && !x.startsWith('svelte-'));
	return b.tagName.toLowerCase().replace(/[^a-z]/g, '') + (c ? '.' + c : '');
}
const did = (doing: string, page = marks.at(-1)!.page, at = performance.now()) => (marks = [...marks.slice(-30), { at, page, doing }]);
export function add(what: string, from: number, to: number, rank = 2) {
	if (to - from < 1 || spans.length > 3000) return;
	const last = marks.findLast((m) => m.at <= from) ?? marks[0];
	spans.push({ from, to, what, rank, mark: from - last.at < 5000 ? last : { ...last, doing: 'in the background' } });
}
/** The time since the last look, each moment counted once: what runs at the same time shares it. The longest parts only. */
export function take(): Part[] {
	const sums = new Map<string, Part>();
	const edges = [...new Set(spans.flatMap((s) => [s.from, s.to]))].sort((a, b) => a - b);
	const all = spans.sort((a, b) => a.from - b.from);
	spans = [];
	let open: Span[] = [], next = 0;
	for (let i = 0; i + 1 < edges.length; i++) {
		open = open.filter((s) => s.to > edges[i]);
		while (next < all.length && all[next].from <= edges[i]) open.push(all[next++]);
		const top = Math.min(...open.map((s) => s.rank));
		const now = open.filter((s) => s.rank === top);
		for (const { what, mark: { page, doing } } of now) {
			const k = `${page}|${doing}|${what}`;
			const p = sums.get(k) ?? { page, doing, what, ms: 0 };
			p.ms += (edges[i + 1] - edges[i]) / now.length;
			sums.set(k, p);
		}
	}
	return [...sums.values()].map((p) => ({ ...p, ms: Math.min(600_000, Math.round(p.ms)) })).filter((p) => p.ms > 0).sort((a, b) => b.ms - a.ms).slice(0, MOST);
}
export function onPage(id: string | null | undefined) {
	const from = performance.now();
	did('open the page', id || '/', from);
	// Two frames later the new page is on the screen.
	requestAnimationFrame(() => requestAnimationFrame(() => add('until it shows', from, performance.now(), 3)));
}
/** Starts once, after the login. `open`: may it send now? */
export function start(open: () => boolean) {
	if (typeof PerformanceObserver === 'undefined') return;
	addEventListener('pointerup', (e) => void did('tap ' + nameOf(e.target as Element | null)), { capture: true, passive: true });
	addEventListener('scroll', () => { if (performance.now() - marks.at(-1)!.at > 300) did('scroll'); }, { capture: true, passive: true });
	const watch = (type: string, f: (e: any) => void) => {
		try {
			new PerformanceObserver((l) => l.getEntries().forEach(f)).observe({ type, buffered: false } as PerformanceObserverInit);
		} catch {
			/* this browser does not measure it */
		}
	};
	if (PerformanceObserver.supportedEntryTypes?.includes('long-animation-frame'))
		watch('long-animation-frame', (e) => {
			const end = e.startTime + e.duration;
			const paint = e.styleAndLayoutStart || end;
			add('script', e.startTime, paint, 1);
			add('layout and paint', paint, end, 1);
		});
	else watch('longtask', (e) => add('script', e.startTime, e.startTime + e.duration, 1));
	watch('resource', (e) => {
		// Not the ones that run by themselves: they would send times all day from a page that nobody uses.
		if (!e.name.includes('/api/v1/') || /\/(changes|jobs\/current|auth\/\w+)(\?|$)/.test(e.name)) return;
		add('wait for ' + route(e.name), e.startTime, e.startTime + e.duration);
	});
	setInterval(() => {
		// A page that is out of sight must not look like one in use.
		if (document.hidden || !open() || !spans.length) return;
		const parts = take();
		if (parts.length) void p2('/auth/uitime', { body: { parts } }).catch(() => undefined);
	}, EVERY);
}
