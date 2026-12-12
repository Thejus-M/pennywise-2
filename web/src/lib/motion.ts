// Small motion helpers. Every effect is skipped when the user asks for
// reduced motion.

export const reduced = () =>
	typeof matchMedia !== 'undefined' && matchMedia('(prefers-reduced-motion: reduce)').matches;

/** Haptics: a short vibration on phones that support it (Android browsers; iPhones
 *  ignore it). Off under reduced motion or when turned off in Settings. */
export type Buzz = 'tap' | 'success' | 'warn';
const BUZZ: Record<Buzz, number | number[]> = { tap: 8, success: [10, 40, 14], warn: [24, 60, 24] };
export const hapticsOn = () => {
	try {
		return localStorage.getItem('pw.haptics') !== '0';
	} catch {
		return true;
	}
};
export function buzz(kind: Buzz = 'tap') {
	if (reduced() || !hapticsOn() || typeof navigator === 'undefined' || typeof navigator.vibrate !== 'function') return;
	try {
		navigator.vibrate(BUZZ[kind]);
	} catch {
		/* not allowed before the first tap */
	}
}

/** Squash and stretch: the element squeezes while pressed and springs back
 *  (CSS in tokens.css: .pressable / .pressed), with a light tap of vibration. */
export function press(node: HTMLElement) {
	node.classList.add('pressable');
	const down = () => {
		if (reduced()) return;
		node.classList.add('pressed');
		if (!(node as HTMLButtonElement).disabled) buzz('tap');
	};
	const up = () => node.classList.remove('pressed');
	node.addEventListener('pointerdown', down);
	for (const e of ['pointerup', 'pointerleave', 'pointercancel']) node.addEventListener(e, up);
	return {
		destroy() {
			node.removeEventListener('pointerdown', down);
			for (const e of ['pointerup', 'pointerleave', 'pointercancel']) node.removeEventListener(e, up);
		}
	};
}

/** Secondary action: a number counts from its old value to the new one
 *  (240 ms, ease-out). `format` turns the number into the shown text. */
export function countUp(node: HTMLElement, params: { value: number; format: (n: number) => string }) {
	let current = params.value;
	let fmt = params.format;
	let frame = 0;
	node.textContent = fmt(current);
	function run(to: number) {
		cancelAnimationFrame(frame);
		if (reduced() || !Number.isFinite(to) || to === current) {
			current = to;
			node.textContent = fmt(to);
			return;
		}
		const from = current;
		const start = performance.now();
		const step = (now: number) => {
			const t = Math.min(1, (now - start) / 240);
			const e = 1 - Math.pow(1 - t, 3);
			current = from + (to - from) * e;
			node.textContent = fmt(current);
			if (t < 1) frame = requestAnimationFrame(step);
			else {
				current = to;
				node.textContent = fmt(to);
			}
		};
		frame = requestAnimationFrame(step);
	}
	return {
		update(p: { value: number; format: (n: number) => string }) {
			fmt = p.format;
			run(p.value);
		},
		destroy() {
			cancelAnimationFrame(frame);
		}
	};
}

/** Exaggerated feedback: re-run a one-shot CSS animation class (pop, shake, flash, pulse). */
export function replay(node: Element | null | undefined, cls: 'pop' | 'shake' | 'flash' | 'pulse' | 'bump' | 'refilter') {
	if (!node || reduced()) return;
	if (cls === 'pop') buzz('success');
	else if (cls === 'shake') buzz('warn');
	node.classList.remove(cls);
	void (node as HTMLElement).offsetWidth;
	node.classList.add(cls);
	node.addEventListener('animationend', () => node.classList.remove(cls), { once: true });
}

// ---- motion library (premium pass) ----------------------------------------
// Durations and curves match the tokens in tokens.css. Every helper does
// nothing (or only fades) under reduced motion.

/** A soft spring with about 4% overshoot, for JS-driven motion. */
export function springOut(t: number): number {
	const c1 = 0.7;
	const c3 = c1 + 1;
	return 1 + c3 * Math.pow(t - 1, 3) + c1 * Math.pow(t - 1, 2);
}
export const quintOut = (t: number) => 1 - Math.pow(1 - t, 5);
export const cubicIn = (t: number) => t * t * t;

type TOpts = { delay?: number; duration?: number; y?: number; x?: number; scale?: number };

/** Svelte transition: rise in (or slide by x/y) and fade. Exit is faster. */
export function rise(_node: Element, { delay = 0, duration = 240, y = 8, x = 0, scale = 1 }: TOpts = {}) {
	if (reduced()) return { duration: 120, css: (t: number) => `opacity:${t}` };
	return {
		delay,
		duration,
		easing: quintOut,
		css: (t: number, u: number) =>
			`opacity:${t};transform:translate(${u * x}px,${u * y}px) scale(${1 - u * (1 - scale)})`
	};
}

/** Svelte transition: a sheet that springs up from the bottom edge. */
export function sheet(node: Element, { duration = 360 }: TOpts = {}) {
	if (reduced()) return { duration: 120, css: (t: number) => `opacity:${t}` };
	const h = (node as HTMLElement).offsetHeight || 300;
	return {
		duration,
		easing: springOut,
		css: (t: number, u: number) => `transform:translateY(${u * Math.min(h, 420)}px);opacity:${Math.min(1, t * 2)}`
	};
}

/** Svelte transition: scale in from a point (pop-overs, dialogs, chips). */
export function popIn(_node: Element, { delay = 0, duration = 240, scale = 0.92 }: TOpts = {}) {
	if (reduced()) return { duration: 120, css: (t: number) => `opacity:${t}` };
	return {
		delay,
		duration,
		easing: springOut,
		css: (t: number, u: number) => `opacity:${Math.min(1, t * 1.6)};transform:scale(${1 - u * (1 - scale)})`
	};
}

/** Svelte transition: a scrim fade. */
export function fadeQuick(_node: Element, { duration = 180 }: TOpts = {}) {
	return { duration: reduced() ? 120 : duration, css: (t: number) => `opacity:${t}` };
}

/** True the first time `key` is asked for in this page session: entrances
 *  (stagger, chart draw, bill print) play once, not on every re-render. */
const seen = new Set<string>();
export function firstTime(key: string): boolean {
	if (seen.has(key)) return false;
	seen.add(key);
	return true;
}

/** The stagger delay (ms) for item i: 28 ms a step, capped at 8 steps. */
export function staggerDelay(i: number, step = 28, cap = 8): number {
	return Math.min(Math.max(0, i), cap) * step;
}

/** Shared indicator: one pill glides to the active child of `node`.
 *  `active` is a CSS selector for the active child (default `.on`). */
export function glide(node: HTMLElement, opts: { active?: string; radius?: string; bg?: string; inset?: number } = {}) {
	const pill = document.createElement('span');
	pill.className = 'glide-pill instant';
	pill.setAttribute('aria-hidden', 'true');
	node.classList.add('glide-host');
	if (getComputedStyle(node).position === 'static') node.style.position = 'relative';
	node.prepend(pill);
	let o = opts;
	function place() {
		// The last match wins: an open sheet's "More" beats the page tab.
		const all = node.querySelectorAll<HTMLElement>(o.active ?? '.on');
		const el = all.length ? all[all.length - 1] : null;
		if (o.radius) pill.style.setProperty('--glide-radius', o.radius);
		if (o.bg) pill.style.setProperty('--glide-bg', o.bg);
		if (!el || el.offsetParent === null) {
			pill.style.opacity = '0';
			return;
		}
		const host = node.getBoundingClientRect();
		const r = el.getBoundingClientRect();
		const i = o.inset ?? 0;
		pill.style.opacity = '1';
		pill.style.width = `${r.width - i * 2}px`;
		pill.style.height = `${r.height - i * 2}px`;
		pill.style.transform = `translate(${r.left - host.left + node.scrollLeft + i}px, ${r.top - host.top + node.scrollTop + i}px)`;
	}
	place();
	// The first placement jumps; later ones glide.
	requestAnimationFrame(() => requestAnimationFrame(() => pill.classList.remove('instant')));
	const mo = new MutationObserver(() => requestAnimationFrame(place));
	mo.observe(node, { subtree: true, attributes: true, attributeFilter: ['class', 'aria-current', 'aria-selected', 'aria-pressed'], childList: true });
	const ro = new ResizeObserver(() => {
		pill.classList.add('instant');
		place();
		requestAnimationFrame(() => pill.classList.remove('instant'));
	});
	ro.observe(node);
	return {
		update(next: typeof opts) {
			o = next;
			place();
		},
		destroy() {
			mo.disconnect();
			ro.disconnect();
			pill.remove();
			node.classList.remove('glide-host');
		}
	};
}

/** A path draws itself (stroke) once, or again when `key` changes. */
export function drawPath(node: SVGPathElement | SVGPolylineElement, params: { key?: string; duration?: number; delay?: number } = {}) {
	let key = params.key;
	function run() {
		if (reduced() || typeof (node as SVGGeometryElement).getTotalLength !== 'function') return;
		const len = (node as SVGGeometryElement).getTotalLength();
		if (!len) return;
		node.animate(
			[
				{ strokeDasharray: `${len}`, strokeDashoffset: `${len}` },
				{ strokeDasharray: `${len}`, strokeDashoffset: '0' }
			],
			{ duration: params.duration ?? 640, delay: params.delay ?? 0, easing: 'cubic-bezier(0.16, 1, 0.3, 1)', fill: 'none' }
		);
	}
	requestAnimationFrame(run);
	return {
		update(p: typeof params) {
			if (p.key !== key) {
				key = p.key;
				requestAnimationFrame(run);
			}
		}
	};
}

/** Linear interpolation between two equal-length number arrays (chart
 *  morphs: the old month's values flow into the new month's). */
export function lerpArrays(a: number[], b: number[], t: number): number[] {
	const n = b.length;
	const out = new Array(n);
	for (let i = 0; i < n; i++) {
		const from = a[Math.min(i, a.length - 1)] ?? 0;
		out[i] = from + (b[i] - from) * t;
	}
	return out;
}

/** Tween an array of numbers to new values (rAF, ease-out); calls `set`
 *  each frame. Returns a cancel function. */
export function tweenArray(from: number[], to: number[], set: (v: number[]) => void, duration = 420): () => void {
	if (reduced() || from.length === 0) {
		set(to);
		return () => {};
	}
	let frame = 0;
	const start = performance.now();
	const step = (now: number) => {
		const t = Math.min(1, (now - start) / duration);
		set(lerpArrays(from, to, quintOut(t)));
		if (t < 1) frame = requestAnimationFrame(step);
	};
	frame = requestAnimationFrame(step);
	return () => cancelAnimationFrame(frame);
}

/** Order of the main pages, for direction-aware page transitions. */
export const PAGE_ORDER = ['/', '/insights', '/transactions', '/bills', '/accounts', '/receipts', '/trips', '/settings'];
export function pageDirection(from: string | undefined, to: string | undefined): 'forward' | 'back' | 'none' {
	const idx = (p?: string) => (p ? PAGE_ORDER.findIndex((x) => (x === '/' ? p === '/' : p.startsWith(x))) : -1);
	const a = idx(from);
	const b = idx(to);
	if (a === -1 || b === -1 || a === b) return 'none';
	return b > a ? 'forward' : 'back';
}

/** Theme reveal: the new theme spreads as a circle from (x, y). */
export function revealTheme(apply: () => void, x?: number, y?: number) {
	const doc = document as Document & { startViewTransition?: (cb: () => void) => { ready: Promise<void> } };
	if (!doc.startViewTransition || reduced()) {
		apply();
		return;
	}
	const cx = x ?? innerWidth / 2;
	const cy = y ?? innerHeight / 2;
	const r = Math.hypot(Math.max(cx, innerWidth - cx), Math.max(cy, innerHeight - cy));
	document.documentElement.classList.add('theme-vt');
	const vt = doc.startViewTransition(apply);
	vt.ready
		.then(() => {
			document.documentElement.animate(
				{ clipPath: [`circle(0px at ${cx}px ${cy}px)`, `circle(${r}px at ${cx}px ${cy}px)`] },
				{ duration: 520, easing: 'cubic-bezier(0.16, 1, 0.3, 1)', pseudoElement: '::view-transition-new(root)' }
			);
		})
		.catch(() => undefined);
	(vt as unknown as { finished?: Promise<void> }).finished?.finally(() => document.documentElement.classList.remove('theme-vt'));
}
