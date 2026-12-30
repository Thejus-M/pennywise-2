import { OLD_ON_TOP, playEffect, type EffectId } from './theme-effects.ts';
// Small motion helpers. Every effect is skipped when the user asks for
// reduced motion.

export const reduced = () =>
	typeof matchMedia !== 'undefined' && matchMedia('(prefers-reduced-motion: reduce)').matches;

/** Haptics: a short vibration on phones that support it (Android browsers; iPhones
 *  ignore it). Turned off in Settings. Less than about 12 ms, many phones do not move. */
export type Buzz = 'tap' | 'pick' | 'press' | 'success' | 'warn';
const BUZZ: Record<Buzz, number | number[]> = { pick: 12, tap: 16, press: 24, success: [16, 60, 28], warn: [32, 60, 32, 60, 32] };
const RESULT = (k: Buzz) => k === 'success' || k === 'warn';
/** Firefox on Android has the function and says yes, but never vibrates (bug 1653318). */
export const canVibrate = () => typeof navigator !== 'undefined' && typeof navigator.vibrate === 'function' && !/firefox/i.test(navigator.userAgent);
export const hapticsOn = () => {
	try {
		return localStorage.getItem('pw.haptics') !== '0';
	} catch {
		return true;
	}
};
let last = { at: -1e9, kind: 'tap' as Buzz };
export function buzz(kind: Buzz = 'tap') {
	if (!hapticsOn() || !canVibrate()) return;
	// The tap itself and the code behind the button both ask: once is enough.
	const at = performance.now();
	if (at - last.at < 80 && (last.kind === kind || !RESULT(kind))) return;
	last = { at, kind };
	try {
		navigator.vibrate(BUZZ[kind]);
	} catch {
		/* not allowed before the first tap */
	}
}
let touchAt = -1e9;
/** A finger pressed something. */
export const touched = () => void (touchAt = performance.now());
/** How a save ended: felt only by the person who just tapped. */
export function buzzResult(kind: 'success' | 'warn') {
	if (performance.now() - touchAt < 10_000) buzz(kind);
}

/** Squash and stretch: the element squeezes while pressed and springs back
 *  (CSS in tokens.css: .pressable / .pressed). The vibration is in touch.ts. */
export function press(node: HTMLElement) {
	node.classList.add('pressable');
	const down = () => {
		if (reduced()) return;
		node.classList.add('pressed');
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
export function replay(node: Element | null | undefined, cls: 'pop' | 'shake' | 'flash' | 'pulse' | 'bump' | 'refilter' | 'lit') {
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
export const PAGE_ORDER = ['/', '/insights', '/transactions', '/bills', '/accounts', '/receipts', '/people', '/vehicles', '/trips', '/settings'];
export function pageDirection(from: string | undefined, to: string | undefined): 'forward' | 'back' | 'none' {
	const idx = (p?: string) => (p ? PAGE_ORDER.findIndex((x) => (x === '/' ? p === '/' : p.startsWith(x))) : -1);
	const a = idx(from);
	const b = idx(to);
	if (a === -1 || b === -1 || a === b) return 'none';
	return b > a ? 'forward' : 'back';
}

/** The theme changes with the effect that this device chose (theme-effects.ts). The browser holds a
 *  picture of the page before and shows the page after; `from` is the button that was pressed. */
export function pourTheme(apply: () => void, from: Element | null, effect: EffectId, dark: boolean) {
	const doc = document as Document & { startViewTransition?: (cb: () => void) => { ready: Promise<void>; finished?: Promise<void>; skipTransition?: () => void } };
	if (effect === 'none' || !doc.startViewTransition || reduced() || document.visibilityState === 'hidden') return apply();
	const root = document.documentElement;
	const box = from?.getBoundingClientRect();
	const [x, y] = box?.width ? [box.left + box.width / 2, box.top + box.height / 2] : [innerWidth / 2, innerHeight / 2];
	document.querySelector('.theme-fx')?.remove();
	const fx = document.createElement('div');
	fx.className = 'theme-fx';
	fx.setAttribute('aria-hidden', 'true');
	root.classList.add('theme-vt');
	root.classList.toggle('old-top', OLD_ON_TOP.has(effect));
	const moves: Animation[] = [];
	const vt = doc.startViewTransition(() => {
		apply();
		document.body.append(fx);
	});
	pouring = vt;
	vt.ready
		.then(() => {
			playEffect(effect, {
				w: innerWidth, h: innerHeight, x, y, dark, fx,
				move: (layer, frames, ms) => {
					const m = root.animate(frames, { duration: ms, easing: 'linear', fill: 'forwards', pseudoElement: `::view-transition-${layer}(root)` });
					moves.push(m);
					return m;
				}
			});
		})
		.catch(() => undefined);
	// A second press ends the first one: only the last takes the marks away.
	void Promise.resolve(vt.finished).catch(() => undefined).finally(() => {
		fx.remove();
		// They hold their last frame, and would hold it in the next change too.
		for (const m of moves) m.cancel();
		if (pouring === vt) root.classList.remove('theme-vt', 'old-top');
	});
}
let pouring: unknown;

// ---- touch helpers: hold to confirm, collapse -------------------------------

/** The key that confirmed is still down: until it comes up it does nothing else, wherever the focus goes. */
function untilUp(key: string) {
	const stop = (e: Event) => {
		if (e instanceof KeyboardEvent && e.key !== key) return;
		e.preventDefault();
		e.stopImmediatePropagation();
		if (e.type === 'keyup') setTimeout(off);
	};
	const names = ['keydown', 'keypress', 'keyup', 'click'];
	const off = () => {
		for (const n of names) window.removeEventListener(n, stop, true);
		window.removeEventListener('blur', off);
		window.removeEventListener('pointerdown', off, true);
	};
	for (const n of names) window.addEventListener(n, stop, true);
	window.addEventListener('blur', off);
	window.addEventListener('pointerdown', off, true);
}

/** Hold to confirm: press and hold a button; a bar grows from its middle to its edges (CSS var --hold,
 *  0 to 1) and `onConfirm` runs at the end. Let go early: it goes back, and `onShort` can say what the button does.
 *  Keyboard: hold Enter or Space. A screen reader sends a click with no press: the first one tells, the second
 *  one does it. Under reduced motion the hold is shorter. */
export function holdConfirm(node: HTMLElement, params: { onConfirm: () => void; onShort?: () => void; duration?: number }) {
	let p = params;
	let frame = 0;
	let start = 0;
	let from = 0;
	let holding = false;
	let pressed = false; // a press came before this click
	let told = false;
	let byKey = '';
	const total = () => (reduced() ? 400 : (p.duration ?? 700));
	const off = () => (node as HTMLButtonElement).disabled || node.getAttribute('aria-disabled') === 'true';
	function set(v: number) {
		node.style.setProperty('--hold', String(v));
	}
	function tick(now: number) {
		const v = Math.min(1, from + (now - start) / total());
		set(v);
		if (v >= 1) {
			holding = told = false;
			node.classList.remove('holding');
			buzz('success');
			set(0);
			if (byKey) untilUp(byKey);
			p.onConfirm();
			return;
		}
		frame = requestAnimationFrame(tick);
	}
	function begin() {
		if (holding || off()) return;
		holding = true;
		from = Number(node.style.getPropertyValue('--hold')) || 0;
		start = performance.now();
		node.classList.add('holding');
		buzz('tap');
		cancelAnimationFrame(frame);
		frame = requestAnimationFrame(tick);
	}
	function end(short = false) {
		if (!holding) return;
		holding = false;
		node.classList.remove('holding');
		cancelAnimationFrame(frame);
		if (short) p.onShort?.();
		// Drain back.
		const v0 = Number(node.style.getPropertyValue('--hold')) || 0;
		const t0 = performance.now();
		const drain = (now: number) => {
			const v = v0 * (1 - Math.min(1, (now - t0) / 260));
			set(v);
			if (v > 0 && !holding) frame = requestAnimationFrame(drain);
		};
		frame = requestAnimationFrame(drain);
	}
	const down = (e: PointerEvent) => {
		if (e.button) return;
		pressed = true;
		byKey = '';
		begin();
	};
	const up = () => end(true);
	const away = () => end();
	const kd = (e: KeyboardEvent) => {
		if (e.key !== 'Enter' && e.key !== ' ') return;
		e.preventDefault();
		byKey = e.key;
		if (!e.repeat) begin();
	};
	const ku = (e: KeyboardEvent) => {
		if (e.key !== 'Enter' && e.key !== ' ') return;
		e.preventDefault(); // Space clicks when it comes up
		end(true);
	};
	const click = (e: MouseEvent) => {
		e.preventDefault();
		e.stopImmediatePropagation();
		if (pressed) return void (pressed = false);
		if (off()) return;
		if (told) {
			told = false;
			return p.onConfirm();
		}
		told = true;
		p.onShort?.();
	};
	const menu = (e: Event) => e.preventDefault();
	const on: [string, EventListener, boolean?][] = [
		['pointerdown', down as EventListener], ['pointerup', up], ['pointerleave', away], ['pointercancel', away],
		['keydown', kd as EventListener], ['keyup', ku as EventListener], ['blur', away], ['contextmenu', menu], ['click', click as EventListener, true]
	];
	node.classList.add('holdable');
	node.setAttribute('aria-description', 'Press and hold to confirm');
	node.style.touchAction = 'pan-y';
	for (const [n, f, c] of on) node.addEventListener(n, f, c);
	return {
		update(n: typeof params) {
			p = n;
		},
		destroy() {
			cancelAnimationFrame(frame);
			for (const [n, f, c] of on) node.removeEventListener(n, f, c);
			node.classList.remove('holdable', 'holding');
			node.removeAttribute('aria-description');
			node.style.removeProperty('--hold');
			node.style.touchAction = '';
		}
	};
}

/** Svelte transition for a removed list item: it fades and its height, padding
 *  and margin fold to zero, so the rows below slide up into the gap. */
export function collapse(node: Element, { duration = 280 }: { duration?: number } = {}) {
	if (reduced()) return { duration: 120, css: (t: number) => `opacity:${t}` };
	const s = getComputedStyle(node);
	const h = parseFloat(s.height) || 0;
	const pt = parseFloat(s.paddingTop);
	const pb = parseFloat(s.paddingBottom);
	const mt = parseFloat(s.marginTop);
	const mb = parseFloat(s.marginBottom);
	return {
		duration,
		easing: quintOut,
		css: (t: number) =>
			`overflow:hidden;opacity:${Math.min(1, t * 1.5)};height:${t * h}px;padding-top:${t * pt}px;padding-bottom:${t * pb}px;margin-top:${t * mt}px;margin-bottom:${t * mb}px;transform:translateX(${(1 - t) * -24}px)`
	};
}

/** Velocity tilt: the node leans in the direction the pointer or finger moves,
 *  more when faster, and settles back when it stops. Not tied to position. */
export function velocityTilt(node: HTMLElement, params: { max?: number } = {}) {
	if (reduced()) return {};
	const max = params.max ?? 7;
	let lx = 0;
	let ly = 0;
	let lt = 0;
	let rx = 0;
	let ry = 0;
	let frame = 0;
	let idle: ReturnType<typeof setTimeout>;
	const apply = () => {
		node.style.transform = `perspective(700px) rotateX(${rx.toFixed(2)}deg) rotateY(${ry.toFixed(2)}deg)`;
	};
	function move(e: PointerEvent) {
		const dt = Math.max(1, e.timeStamp - lt);
		if (lt && dt < 80) {
			const vx = (e.clientX - lx) / dt;
			const vy = (e.clientY - ly) / dt;
			ry = Math.max(-max, Math.min(max, ry + vx * 3));
			rx = Math.max(-max, Math.min(max, rx - vy * 3));
			cancelAnimationFrame(frame);
			frame = requestAnimationFrame(apply);
		}
		lx = e.clientX;
		ly = e.clientY;
		lt = e.timeStamp;
		clearTimeout(idle);
		idle = setTimeout(settle, 90);
	}
	function settle() {
		rx = 0;
		ry = 0;
		lt = 0;
		node.style.transition = 'transform 420ms cubic-bezier(0.34, 1.4, 0.64, 1)';
		node.style.transform = '';
		setTimeout(() => (node.style.transition = ''), 440);
	}
	node.addEventListener('pointermove', move);
	node.addEventListener('pointerleave', settle);
	return {
		destroy() {
			clearTimeout(idle);
			cancelAnimationFrame(frame);
			node.removeEventListener('pointermove', move);
			node.removeEventListener('pointerleave', settle);
		}
	};
}

/** Text decode: the text scrambles and settles letter by letter, left to
 *  right, in about 520 ms. Digits scramble to digits, letters to letters, and
 *  spaces and punctuation stay put. Plain text when motion is reduced. */
export function decodeText(node: HTMLElement, text: string) {
	let frame = 0;
	let current = '';
	const glyph = (c: string) => {
		if (/\d/.test(c)) return String.fromCharCode(48 + Math.floor(Math.random() * 10));
		if (/[a-z]/.test(c)) return String.fromCharCode(97 + Math.floor(Math.random() * 26));
		if (/[A-Z]/.test(c)) return String.fromCharCode(65 + Math.floor(Math.random() * 26));
		return c;
	};
	function run(to: string) {
		cancelAnimationFrame(frame);
		if (reduced() || to === current || !to) {
			node.textContent = to;
			current = to;
			return;
		}
		current = to;
		const start = performance.now();
		const total = Math.min(700, 260 + to.length * 22);
		const step = (now: number) => {
			const p = Math.min(1, (now - start) / total);
			const settled = Math.floor(p * to.length);
			let out = '';
			for (let i = 0; i < to.length; i++) out += i < settled ? to[i] : glyph(to[i]);
			node.textContent = p >= 1 ? to : out;
			if (p < 1) frame = requestAnimationFrame(step);
		};
		frame = requestAnimationFrame(step);
	}
	node.setAttribute('aria-label', text);
	run(text);
	return {
		update(next: string) {
			node.setAttribute('aria-label', next);
			run(next);
		},
		destroy() {
			cancelAnimationFrame(frame);
		}
	};
}

/** Avatar fan-out: each avatar slides out from the stack it sat in, one after
 *  the other, with a small spring. `i` is its place in the row. Fade only when
 *  motion is reduced. */
export function fanOut(_node: Element, { i = 0, gap = 30, duration = 340, step = 36, axis = 'x' }: { i?: number; gap?: number; duration?: number; step?: number; axis?: 'x' | 'y' } = {}) {
	if (reduced()) return { duration: 120, css: (t: number) => `opacity:${t}` };
	return {
		delay: Math.min(i, 8) * step,
		duration,
		easing: springOut,
		css: (t: number, u: number) => `opacity:${Math.min(1, t * 2.2)};transform:translate${axis.toUpperCase()}(${-u * i * gap}px) scale(${1 - u * 0.4})`
	};
}
