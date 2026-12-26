// Runs before the app. The app thinks that it lives at "/" on the day of the recording.
(() => {
	const BASE = '/pennywise-2/', DAY = '2026-12-26';
	// The clock: the same time of day, on the recorded day. The figures are of that day.
	const real = Date, now = new real(), then = new real(`${DAY}T00:00:00`);
	const back = Math.round((new real(now.getFullYear(), now.getMonth(), now.getDate()) - then) / 864e5) * 864e5;
	const at = () => real.now() - back;
	globalThis.Date = class extends real { constructor(...a) { super(...(a.length ? a : [at()])); } static now() { return at(); } };
	// The address: the app sees "/bills", the browser shows "/pennywise-2/bills".
	const cut = (p) => (p.startsWith(BASE) ? '/' + p.slice(BASE.length) : p);
	globalThis.demoPath = () => cut(location.pathname);
	Object.defineProperty(document, 'baseURI', { get: () => location.origin + cut(location.pathname) + location.search });
	const { pushState, replaceState } = History.prototype;
	const strip = () => replaceState.call(history, history.state, '', cut(location.pathname).replace(/^\/app\.html$/, '/') + location.search + location.hash);
	const show = () => { if (!location.pathname.startsWith(BASE)) replaceState.call(history, history.state, '', BASE + location.pathname.slice(1) + location.search + location.hash); };
	const out = (u) => { const x = new URL(u ?? location.href, location.origin + cut(location.pathname)); return BASE + cut(x.pathname).slice(1) + x.search + x.hash; };
	// While the app starts, it reads the address by itself: no prefix until its first page shows.
	let up = false;
	if (BASE !== '/') {
		strip();
		history.pushState = (s, t, u) => pushState.call(history, s, t, up ? out(u) : u);
		history.replaceState = (s, t, u) => replaceState.call(history, s, t, up ? out(u) : u);
		addEventListener('popstate', () => { strip(); setTimeout(show); }, true);
		// A link that opens another tab, or is copied, needs the whole address.
		const whole = (e) => {
			const a = e.target.closest?.('a[href^="/"]');
			if (!a) return;
			const app = '/' + a.getAttribute('href').replace(BASE, '').replace(/^\//, '');
			const plain = e.type === 'click' && !(e.ctrlKey || e.metaKey || e.shiftKey);
			a.setAttribute('href', plain ? app : BASE + app.slice(1));
			if (!plain) setTimeout(() => a.setAttribute('href', app), e.type === 'contextmenu' ? 20_000 : 500);
		};
		for (const kind of ['click', 'auxclick', 'contextmenu']) addEventListener(kind, whole, true);
		const look = setInterval(() => { if (document.querySelector('.app nav, .app main')) { clearInterval(look); setTimeout(() => { up = true; show(); }, 300); } }, 150);
	}
	// The app's own worker would take the place of the demo's.
	const sw = navigator.serviceWorker;
	if (sw) sw.register = () => sw.ready;
	try { localStorage.setItem('pw2.fingerprint.no', 'demo.pennywise'); localStorage.removeItem('pw.autolock'); } catch { /* storage is blocked */ }
})();
