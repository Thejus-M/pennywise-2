// The guided start: a card that says what comes next and a ring around the button to press. It follows
// what the visitor did (the worker keeps that) and which page is open, so it cannot get stuck.
(() => {
	const BASE = '/pennywise-2/';
	const $ = (q, r = document) => [...r.querySelectorAll(q)].find((e) => e.offsetParent !== null || e.closest('dialog[open]')) ?? null;
	const button = (words, r = document) => [...r.querySelectorAll('button, a')].find((e) => e.offsetParent !== null && words.test(e.textContent.trim())) ?? null;
	const get = (k) => { try { return localStorage.getItem(k); } catch { return null; } };
	const put = (k, v) => { try { v === null ? localStorage.removeItem(k) : localStorage.setItem(k, v); } catch { /* storage is blocked */ } };
	const api = (p, method = 'GET') => fetch('/api/v1/demo/' + p, { method }).then((r) => r.json());
	/** 'on', 'pay' (saw the payments), 'bill' (saw the bill), 'split' (saw how to split it), 'off'. */
	let at = get('demo.tour') ?? 'hello';
	const to = (v) => { at = v; put('demo.tour', v); draw(); };
	const go = (href) => {
		const nav = $(`nav a[href="${href}"]`);
		if (nav) return nav.click();
		const a = document.createElement('a');
		a.href = href;
		(document.querySelector('.app') ?? document.body).append(a);
		a.click();
		a.remove();
	};

	// ---- nobody can type a real login here, and no photo of the visitor is used
	const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
	function fill(el, v) {
		el.readOnly = true;
		if (el.value === v) return;
		set.call(el, v);
		el.dispatchEvent(new Event('input', { bubbles: true }));
	}
	function lock() {
		for (const p of document.querySelectorAll('input[type=password], .pass input')) {
			fill(p, 'made-up');
			const form = p.closest('form');
			for (const u of form?.querySelectorAll('input[autocomplete=off]:not([type=password])') ?? []) fill(u, 'demo.user');
		}
		for (const d of document.querySelectorAll('.boxes input')) d.readOnly = true;
	}
	async function sample(el) {
		const name = 'IMG_20261221_190500.jpg';
		const c = document.createElement('canvas');
		[c.width, c.height] = [600, 900];
		const x = c.getContext('2d');
		x.fillStyle = '#fff';
		x.fillRect(0, 0, 600, 900);
		x.fillStyle = '#222';
		x.font = '40px sans-serif';
		x.fillText('Fresh Mart', 60, 100);
		const blob = await new Promise((r) => c.toBlob(r, 'image/jpeg'));
		const d = new DataTransfer();
		d.items.add(new File([blob], name, { type: 'image/jpeg' }));
		el.files = d.files;
		el.dispatchEvent(new Event('change', { bubbles: true }));
	}
	HTMLInputElement.prototype.click = new Proxy(HTMLInputElement.prototype.click, { apply: (f, el, a) => (el.type === 'file' ? void sample(el) : Reflect.apply(f, el, a)) });
	addEventListener('click', (e) => { if (e.target instanceof HTMLInputElement && e.target.type === 'file') { e.preventDefault(); void sample(e.target); } }, true);
	// A code from a real SMS has no place here; the tour's own paste is not a trusted one.
	addEventListener('paste', (e) => { if (e.isTrusted && e.target.closest?.('.boxes')) { e.preventDefault(); e.stopImmediatePropagation(); } }, true);
	for (const kind of ['dragenter', 'dragover']) addEventListener(kind, (e) => { if (e.dataTransfer?.types.includes('Files')) { e.preventDefault(); e.stopImmediatePropagation(); e.dataTransfer.dropEffect = 'none'; } }, true);
	for (const kind of ['drop', 'paste']) addEventListener(kind, (e) => { if ((e.dataTransfer ?? e.clipboardData)?.files?.length) { e.preventDefault(); e.stopImmediatePropagation(); } }, true);

	// ---- what comes next
	const code = () => {
		const first = $('.boxes input');
		if (!first) return;
		const d = new DataTransfer();
		d.setData('text', '482913');
		first.dispatchEvent(new ClipboardEvent('paste', { clipboardData: d, bubbles: true, cancelable: true }));
	};
	const press = (el) => () => el.click();
	function step(s) {
		const path = globalThis.demoPath();
		const busy = s.job && !s.job.over && !s.job.stopped;
		// The code comes from here at each fetch, also long after the tour.
		if (s.asks && document.querySelector('dialog[open] .boxes')) return { n: s.has ? 0 : 2, head: 'The bank asks for a code', text: 'It comes as an SMS. The demo has one ready.', next: 'Fill the code', run: code, ...(s.has ? { skip: '' } : {}) };
		if (at === 'off') return null;
		if (at === 'hello') return { mid: true, head: 'Welcome to pennywise', text: 'See how a new user starts: add a bank, fetch the payments, add a bill, split it. You can close this guide at any time. All data is made up, and nothing that you do leaves this browser.', next: 'Start the tour', run: () => to('on'), skip: 'Show me everything' };
		if (!s.bank) {
			if (path !== '/settings/banks') return { n: 1, el: $('main a[href="/settings/banks"]'), head: 'Start with a bank', text: 'Pennywise reads your payments from the bank. You type nothing.', next: 'Add a bank', run: () => go('/settings/banks') };
			const form = $('#add-bank form');
			if (!form) return { n: 1, el: button(/^Add a bank$/, $('#add-bank') ?? document), head: 'Add a bank', text: 'Tap the button. The form opens.' };
			const add = $('button[type=submit]', form);
			return { n: 1, el: add, head: 'The login is filled in', text: 'It is made up, and you cannot type here. In the real app the login is kept encrypted on your own computer.', next: 'Add it', run: press(add) };
		}
		if (!s.has) {
			if (!s.asks && document.querySelector('dialog[open]')) return { n: 2, head: 'The bank checks the code', text: 'One moment.' };
			if (busy) {
				const watch = [...document.querySelectorAll('.dock button')].find((b) => /^Watch$/.test(b.textContent.trim()));
				return { n: 2, el: watch, head: 'The fetch works alone', text: 'Three banks at once. Tap “Watch” to see the page of a bank as Pennywise reads it.', ...(watch ? { next: 'Watch', run: press(watch) } : {}) };
			}
			const all = path === '/' ? button(/^Fetch (all banks|SBI)/, document.querySelector('main') ?? document) : null;
			return all ? { n: 2, el: all, head: 'Now fetch', text: 'One button reads all your banks.', next: 'Fetch', run: press(all) } : { n: 2, el: [...document.querySelectorAll('nav a[href="/"]')].filter((e) => e.offsetParent !== null).at(-1), head: 'The banks are ready', text: 'Go to Home and fetch your payments.', next: 'Go to Home', run: () => go('/') };
		}
		if (at === 'on') {
			// The list of the fetch is read: it makes room.
			const shut = path === '/transactions' && $('section[aria-label="Bank fetch"] button[aria-label=Close]');
			if (shut) shut.click();
			if (path !== '/transactions') return { n: 3, el: $('nav a[href="/transactions"]'), head: 'Your payments are here', text: 'Balances, cards and a year of payments.', next: 'See the payments', run: () => go('/transactions') };
			return { n: 3, head: 'Each payment has a category', text: 'Tap a payment for its details. You can change the name, split it with friends, or add its bill.', next: 'Next: add a bill', run: () => { to('pay'); go('/receipts'); } };
		}
		if (at === 'pay') {
			if (!s.bill) {
				if (path !== '/receipts') return { n: 4, el: $('nav a[href="/receipts"]'), head: 'Add a bill', text: 'Take a photo of a paper bill, or use a screenshot of an order.', next: 'Go to Receipts', run: () => go('/receipts') };
				const add = button(/^Add a bill/);
				return { n: 4, el: add, head: 'Add a photo of a bill', text: 'The demo uses its own sample photo. It does not open your files.', next: 'Add the sample', run: add ? press(add) : () => go('/receipts') };
			}
			const slip = document.querySelector('section[aria-label="Reading a bill"]');
			if (!s.read || (slip && !button(/Open$/, slip))) return { n: 4, head: 'A model on your own computer reads it', text: 'You see its words as they come. No photo goes to a cloud service.' };
			return { n: 4, head: 'The bill found its payment', text: 'The items, their prices and categories are on the payment now.', next: slip ? 'Open the bill' : 'Next', run: () => { if (slip) button(/Open$/, slip)?.click(); to('bill'); } };
		}
		if (document.querySelector('[role=dialog], dialog[open]')) return { n: 4, head: 'Each item with its price', text: 'In the real app, a tap on a value corrects it. Close the bill to go on.', skip: '' };
		if (at === 'bill' && s.txn) {
			if (path !== '/split/' + s.txn) return { n: 5, head: 'Now split it with friends', text: 'Nobody shares this bill yet. You choose who had what.', next: 'Split the bill', run: () => go('/split/' + s.txn), skip: 'Not now', no: () => to('split') };
			return { n: 5, head: 'Who had what?', text: 'Add the people, then tap the ones who shared an item. Each part is worked out at once. The demo does not save it.', next: 'Done', run: () => { to('split'); go('/transactions'); }, skip: '' };
		}
		return { mid: true, head: 'That was the start', text: 'Look around: Bills, Trips, People, Insights and Settings have made-up data too. Changes are not kept.', next: 'Look around', run: () => to('off'), skip: '' };
	}

	// ---- the card and the ring
	const css = document.createElement('style');
	css.textContent = `
		.demo-card{position:fixed;z-index:101;left:50%;translate:-50% 0;box-sizing:border-box;width:min(380px,calc(100vw - 24px));padding:12px 14px 10px;border:1px solid #f0a33a;border-radius:16px;background:#201b13;color:#f4eee3;box-shadow:0 14px 40px rgb(0 0 0/.45);font:14px/1.45 system-ui,sans-serif}
		.demo-card.top{top:26px}.demo-card.low{bottom:calc(var(--tabbar-h,0px) + 16px)}.demo-card.mid{top:50%;translate:-50% -50%}
		.demo-room main{padding-bottom:var(--demo-room)!important}
		dialog .demo-card{position:relative;inset:auto;translate:none;width:100%;margin:14px 0 4px}
		.demo-card b{display:block;padding-right:36px;font-size:16px;line-height:1.3}.demo-card p{margin:4px 0 10px;color:#d8cfbf}
		.demo-card div{display:flex;align-items:center;gap:8px}.demo-card small{margin-right:auto;color:#b3a78f;font-size:12px}
		.demo-card button,.demo-pill{border:0;border-radius:10px;cursor:pointer;font:600 14px/1 system-ui,sans-serif}
		.demo-card button{min-height:44px;padding:0 14px;background:transparent;color:#e6d6b8}.demo-card button.go{background:#f0a33a;color:#1a1204}
		.demo-card .x{position:absolute;top:2px;right:2px;width:44px;padding:0;font-size:22px;color:#b3a78f}
		.demo-card button:focus-visible,.demo-pill:focus-visible{outline:2px solid #fff;outline-offset:2px}
		.demo-ring{position:fixed;z-index:89;pointer-events:none;border:3px solid #f0a33a;border-radius:14px;box-shadow:0 0 0 4px rgb(240 163 58/.25)}
		.demo-pill{position:fixed;top:0;left:50%;translate:-50% 0;z-index:60;padding:4px 12px 5px;border-radius:0 0 10px 10px;background:#f0a33a;color:#1a1204;font-size:11px;white-space:nowrap}
		.demo-pill::after{content:'';position:absolute;inset:0 -10px -14px}
		@media (max-width:899px){.demo-pill span{display:none}}
		@media (prefers-reduced-motion:no-preference){.demo-card{animation:demo-in .25s ease-out}@keyframes demo-in{from{opacity:0}}}`;
	const card = document.createElement('section');
	card.setAttribute('role', 'status');
	card.setAttribute('aria-label', 'Tour');
	const ring = document.createElement('i');
	ring.className = 'demo-ring';
	ring.setAttribute('aria-hidden', 'true');
	const pill = document.createElement('button');
	pill.type = 'button';
	pill.className = 'demo-pill';
	const word = document.createTextNode('');
	pill.append('Demo', Object.assign(document.createElement('span'), { textContent: ', made-up data' }), word);
	/** The visitor closed the guide: it stays away until the tab at the top calls it back. */
	let shut = get('demo.shut') === '1';
	const hide = (v) => { shut = v; put('demo.shut', v ? '1' : null); draw(); };
	let last = '', seen = null, run = null;

	/** Everything that the app and the worker remember, then the first page. */
	async function again(how) {
		await api(how, 'POST');
		for (const db of (await indexedDB.databases?.().catch(() => [])) ?? []) if (db.name) indexedDB.deleteDatabase(db.name);
		try { const keep = how === 'skip'; localStorage.clear(); sessionStorage.clear(); if (keep) put('demo.tour', 'off'); } catch { /* storage is blocked */ }
		location.href = BASE;
	}
	pill.onclick = () => (shut && at !== 'off' ? hide(false) : void again('reset'));

	function draw() {
		if (!seen || !document.querySelector('.app nav, .app main')) return;
		const st = step(seen);
		word.data = shut && at !== 'off' ? ' · Show the guide' : ' · Start again';
		if (!st || shut) return card.remove(), ring.remove(), document.documentElement.classList.remove('demo-room');
		run = st.run;
		const text = JSON.stringify([st.n, st.head, st.text, st.next, st.skip]);
		const fresh = text !== last;
		if (fresh) {
			last = text;
			card.replaceChildren();
			const add = (tag, words, cls = '') => { const e = document.createElement(tag); e.textContent = words; if (cls) e.className = cls; return e; };
			const row = document.createElement('div');
			const skip = add('button', st.skip ?? 'Skip');
			skip.type = 'button';
			skip.onclick = () => (st.no ? st.no() : seen.has && seen.read ? to('off') : void again('skip'));
			row.append(add('small', st.n ? `${st.n} of 5` : ''));
			if (st.skip !== '') row.append(skip);
			if (st.next) { const b = add('button', st.next, 'go'); b.type = 'button'; b.onclick = () => run?.(); row.append(b); }
			const x = add('button', '×', 'x');
			x.type = 'button';
			x.setAttribute('aria-label', 'Close the guide');
			x.onclick = () => hide(true);
			card.append(add('b', st.head), x, add('p', st.text), row);
		}
		// An open window of the app takes all presses: the card goes into it.
		const home = document.querySelector('dialog[open]') ?? document.body;
		if (card.parentNode !== home) home.append(card);
		const box = st.el?.isConnected ? st.el.getBoundingClientRect() : null;
		// The guide goes to the side where it does not cover the button to press or the list of a fetch.
		const dock = document.querySelector('.dock[aria-label]');
		const low = innerHeight - card.offsetHeight - 90;
		// The More menu is as high as the guide: no guide on it.
		card.style.visibility = document.querySelector('.sheet[aria-label=More]') ? 'hidden' : '';
		card.className = `demo-card ${st.mid ? 'mid' : dock || (box && box.bottom > low) ? 'top' : 'low'}`;
		// The page can scroll its last rows out from under the guide.
		document.documentElement.style.setProperty('--demo-room', card.offsetHeight + 110 + 'px');
		document.documentElement.classList.toggle('demo-room', card.classList.contains('low'));
		if (box?.width) {
			if (fresh && (box.bottom < 0 || box.top > innerHeight)) st.el.scrollIntoView({ block: 'center' });
			ring.style.cssText = `left:${box.left - 5}px;top:${box.top - 5}px;width:${box.width + 4}px;height:${box.height + 4}px`;
			if (ring.parentNode !== document.body) document.body.append(ring);
		} else ring.remove();
	}
	async function look() {
		try {
			const was = seen;
			seen = await api('state');
			// The bill is read: the page asks for it itself. Nothing more to do here than to draw.
			draw();
		} catch { /* the worker starts again by itself */ }
		setTimeout(look, at === 'off' ? 1000 : 500);
	}
	new MutationObserver(lock).observe(document.documentElement, { childList: true, subtree: true, attributes: true, attributeFilter: ['type'] });
	addEventListener('scroll', () => at !== 'off' && draw(), { capture: true, passive: true });
	addEventListener('resize', draw);
	document.head.append(css);
	document.body.append(pill);
	void look();
})();
