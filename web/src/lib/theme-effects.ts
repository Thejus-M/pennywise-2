// The ways the theme can change. Each effect moves two layers, the old look and the new one, and may
// draw things over them. The page uses it with the browser's two pictures of itself (motion.ts,
// pourTheme), the preview in Settings with two small cards: both play the very same thing.

export const EFFECTS = [
	{ id: 'splash', label: 'Splash', say: 'The new theme flows out of the button.' },
	{ id: 'coin', label: 'Rolling coin', say: 'A coin rolls across and leaves the new theme behind it.' },
	{ id: 'balloon', label: 'Red balloon', say: 'The balloon rises and lifts the old theme away.' },
	{ id: 'receipt', label: 'Torn receipt', say: 'The old theme tears off like a paper bill.' },
	{ id: 'ledger', label: 'Ledger page', say: 'The page turns like an account book.' },
	{ id: 'jar', label: 'Coin jar', say: 'Coins fill the screen from the bottom.' },
	{ id: 'flip', label: 'Coin flip', say: 'Sun on one side, moon on the other.' },
	{ id: 'none', label: 'No effect', say: 'The theme changes at once.' }
] as const;
export type EffectId = (typeof EFFECTS)[number]['id'];
export const isEffect = (v: string | null): v is EffectId => EFFECTS.some((e) => e.id === v);
/** In these the old look moves away on top of the new one; in the others the new one covers the old. */
export const OLD_ON_TOP: ReadonlySet<string> = new Set(['receipt', 'ledger']);

export type Stage = {
	w: number;
	h: number;
	/** The middle of the button that was pressed. */
	x: number;
	y: number;
	/** Is the new theme the dark one? */
	dark: boolean;
	/** An empty layer above both looks, for coins and balloons. */
	fx: HTMLElement;
	/** Plays frames on one of the two looks. */
	move: (layer: 'old' | 'new', frames: Keyframe[], ms: number) => Animation;
};

const STEPS = 36;
const steps = (f: (t: number) => Keyframe): Keyframe[] => Array.from({ length: STEPS + 1 }, (_, i) => f(i / STEPS));
const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
const mix = (a: number, b: number, t: number) => a + (b - a) * t;
const inOut = (t: number) => (t < 0.5 ? 2 * t * t : 1 - (2 - 2 * t) ** 2 / 2);
const px = (n: number) => `${n.toFixed(1)}px`;
const area = (points: [number, number][]) => `polygon(${points.map(([x, y]) => `${px(x)} ${px(y)}`).join(',')})`;

// ---- drawings ---------------------------------------------------------------

const svg = (box: string, inside: string) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${box}" width="100%" height="100%">${inside}</svg>`;
const metal = (rim: string, face: string, light: string) =>
	`<circle cx="24" cy="24" r="23.5" fill="${rim}"/><circle cx="24" cy="24" r="20" fill="${face}"/><path d="M9 20a16 16 0 0 1 13-12" fill="none" stroke="${light}" stroke-width="2.4" stroke-linecap="round"/>`;
const GOLD = metal('#b9780f', '#f2b035', '#ffe3a1');
const SILVER = metal('#7d879b', '#c4ccdb', '#fff');
const RUPEE = '<path d="M16 14h16M16 20.5h16M16 14c13 0 13 13 0 13l12 9" fill="none" stroke="#8a5608" stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round"/>';
const SUN = '<g stroke="#8a5608" stroke-width="2.6" stroke-linecap="round" fill="none"><circle cx="24" cy="24" r="5.5" fill="#8a5608"/><path d="M24 11.5v3M24 33.5v3M11.5 24h3M33.5 24h3M15.2 15.2l2.1 2.1M30.7 30.7l2.1 2.1M15.2 32.8l2.1-2.1M30.7 17.3l2.1-2.1"/></g>';
const MOON = '<path d="M33 27.5A11 11 0 0 1 20.5 15a11 11 0 1 0 12.5 12.5z" fill="#4a5468"/>';
export const COIN = svg('0 0 48 48', GOLD + RUPEE);
const BALLOON = svg('0 0 60 130', '<path d="M30 74c-3 14 4 20 0 34s2 14 0 22" fill="none" stroke="#9aa0ab" stroke-width="1.4"/><path d="M30 72C14 62 3 46 3 29a27 27 0 0 1 54 0c0 17-11 33-27 43z" fill="#e5484d"/><path d="M25 77h10l-5-7z" fill="#b8343a"/><path d="M13 27c1-8 6-13 12-15" fill="none" stroke="#ffb3b0" stroke-width="3.4" stroke-linecap="round"/>');

function put(fx: HTMLElement, html: string, w: number, h: number): HTMLElement {
	const el = document.createElement('div');
	el.style.cssText = `position:absolute;left:0;top:0;width:${px(w)};height:${px(h)};will-change:transform`;
	el.innerHTML = html;
	fx.append(el);
	return el;
}

// ---- splash -----------------------------------------------------------------

/** How far each direction of the splash runs ahead (0) or behind (1): round fingers of paint, no two
 *  alike. `n` directions all the way round, so the last one meets the first. */
export function drips(n: number, seed: number): number[] {
	const rnd = (i: number) => Math.abs(Math.sin(seed * 7.13 + i * 12.9898) * 43758.5453) % 1;
	const m = 11;
	const drop = Array.from({ length: m }, (_, i) => ({ at: (i + 0.5 + (rnd(i) - 0.5) * 0.5) / m, wide: (0.62 + rnd(i + 31) * 0.25) / m, long: i % 2 ? 0.25 + rnd(i + 57) * 0.35 : 0.6 + rnd(i + 57) * 0.4 }));
	let raw = Array.from({ length: n }, (_, i) => {
		let y = 0;
		for (const d of drop) {
			const far = Math.abs(i / n - d.at);
			const away = Math.min(far, 1 - far) / d.wide;
			if (away < 1) y = Math.max(y, d.long * Math.sqrt(0.5 + 0.5 * Math.cos(away * Math.PI)));
		}
		return 1 - y;
	});
	// The valleys between two fingers are round too.
	for (let k = 0; k < 4; k++) raw = raw.map((y, i) => (raw[(i + n - 1) % n] + 2 * y + raw[(i + 1) % n]) / 4);
	const lo = Math.min(...raw);
	const hi = Math.max(...raw);
	return raw.map((v) => (v - lo) / (hi - lo || 1));
}

/** The new theme at `t` (0 to 1) as a clip: a drop at `x`, `y` (px) that spreads until it covers `reach`. */
export function liquid(t: number, late: number[], x: number, y: number, reach: number): string {
	return area(
		late.map((d, i) => {
			// Round at the start, wavy on the way, and nobody is late at the end.
			const r = t ** 1.6 * (1 - d * 0.3 * Math.min(1, 0.35 + t * 1.6) * (1 - t * t)) * reach * 1.02;
			const a = (i / late.length) * 2 * Math.PI;
			return [x + r * Math.cos(a), y + r * Math.sin(a)];
		})
	);
}
const reachOf = (x: number, y: number, w: number, h: number) => Math.hypot(Math.max(x, w - x), Math.max(y, h - y));

// ---- the effects ------------------------------------------------------------

type Play = (s: Stage) => Animation;
const all: Record<Exclude<EffectId, 'none'>, Play> = {
	splash({ w, h, x, y, move }) {
		const late = drips(180, Math.random() * 6);
		const reach = reachOf(x, y, w, h);
		return move('new', steps((t) => ({ clipPath: liquid(t, late, x, y, reach) })), 950);
	},

	coin({ w, h, x, fx, move }) {
		const d = clamp(Math.min(w, h) * 0.62, 30, 420);
		// It comes from the side of the button.
		const left = x < w / 2;
		const at = (t: number) => mix(-d / 2, w + d / 2, inOut(t) * 0.5 + t * 0.5);
		const coin = put(fx, COIN, d, d);
		coin.animate(
			steps((t) => ({ transform: `translate(${px((left ? at(t) : w - at(t)) - d / 2)}, ${px((h - d) / 2)}) rotate(${((left ? 1 : -1) * at(t) * 360) / (Math.PI * d)}deg)` })),
			{ duration: 1150, fill: 'both' }
		);
		return move('new', steps((t) => ({ clipPath: left ? area([[0, 0], [at(t), 0], [at(t), h], [0, h]]) : area([[w, 0], [w - at(t), 0], [w - at(t), h], [w, h]]) })), 1150);
	},

	balloon({ w, h, x, fx, move }) {
		const bw = clamp(Math.min(w, h) * 0.34, 22, 190);
		const bh = (bw * 130) / 60;
		const sag = h * 0.3;
		const bx = clamp(x, w * 0.25, w * 0.75);
		const sway = (t: number) => Math.sin(t * 7) * w * 0.02;
		/** Where the string holds the old theme. */
		const top = (t: number) => mix(h + bh, -sag - 2, 0.35 * t + 0.65 * t * t);
		put(fx, BALLOON, bw, bh).animate(
			steps((t) => ({ transform: `translate(${px(bx + sway(t) - bw / 2)}, ${px(top(t) - bh + 2)}) rotate(${(Math.sin(t * 7 + 1) * 4).toFixed(2)}deg)` })),
			{ duration: 1350, fill: 'both' }
		);
		const cols = 28;
		return move(
			'new',
			steps((t) => ({
				clipPath: area([
					...Array.from({ length: cols + 1 }, (_, i): [number, number] => {
						const at = (i / cols) * w;
						return [at, top(t) + sag * Math.min(1, Math.abs(at - bx - sway(t)) / (w * 0.6)) ** 1.3];
					}),
					[w, h * 2 + bh],
					[0, h * 2 + bh]
				])
			})),
			1350
		);
	},

	receipt({ w, h, move }) {
		const tooth = clamp(w / 32, 4, 22);
		const n = Math.ceil(w / tooth);
		const edge = Array.from({ length: n + 1 }, (_, i): [number, number] => [Math.min(w, i * tooth), i % 2 ? 0 : tooth]);
		const clip = area([...edge, [w, h], [0, h]]);
		return move(
			'old',
			steps((t) => {
				// It gives way on one side first, then the paper falls.
				const tear = Math.min(1, t / 0.3);
				const fall = Math.max(0, (t - 0.22) / 0.78) ** 2;
				return { clipPath: clip, transformOrigin: '0% 0%', transform: `translate(${px(-w * 0.06 * fall)}, ${px(tooth * 1.4 * tear + (h * 1.25 + w * 0.2) * fall)}) rotate(${(2.2 * tear + 7 * fall).toFixed(2)}deg)` };
			}),
			1050
		);
	},

	ledger({ w, h, move }) {
		return move(
			'old',
			steps((t) => {
				const e = inOut(t);
				return { transformOrigin: '0% 50%', backfaceVisibility: 'hidden', transform: `perspective(${px(Math.max(w, h) * 1.6)}) rotateY(${(-92 * e).toFixed(2)}deg)`, filter: `brightness(${(1 - 0.35 * e).toFixed(3)})` };
			}),
			900
		);
	},

	jar({ w, h, fx, move }) {
		const c = clamp(Math.min(w, h) * 0.14, 10, 64);
		const heap = c * 1.7;
		const level = (t: number) => mix(h + c, -heap, 0.55 * t + 0.45 * t * t);
		const url = `url("data:image/svg+xml,${encodeURIComponent(COIN)}")`;
		for (let i = 0; i < 14; i++) {
			const at = Math.random() * 0.55;
			const lands = Math.min(0.98, at + 0.28);
			const x = (((i * 0.618) % 1) * (w + c)) - c;
			const spin = (Math.random() - 0.5) * 540;
			put(fx, COIN, c, c).animate(
				[
					{ transform: `translate(${px(x)}, ${px(-c * 1.5)})`, easing: 'cubic-bezier(0.5, 0, 0.9, 0.6)' },
					{ transform: `translate(${px(x)}, ${px(level(lands) + c * 0.3)}) rotate(${spin.toFixed(0)}deg)` }
				],
				{ duration: (lands - at) * 1350, delay: at * 1350, fill: 'backwards' }
			);
		}
		const top = put(fx, '', w, heap);
		top.style.background = `${url} 0 100% / ${px(c)} ${px(c)} repeat-x, ${url} ${px(-c / 2)} ${px(c * 0.36)} / ${px(c)} ${px(c)} repeat-x, ${url} ${px(-c * 0.2)} 0 / ${px(c * 1.0)} ${px(c)} repeat-x`;
		top.animate(steps((t) => ({ transform: `translateY(${px(level(t))})` })), { duration: 1350, fill: 'both' });
		return move('new', steps((t) => ({ clipPath: area([[0, level(t) + heap * 0.7], [w, level(t) + heap * 0.7], [w, h * 2], [0, h * 2]]) })), 1350);
	},

	flip({ w, h, x, y, dark, fx, move }) {
		const d = clamp(Math.min(w, h) * 0.36, 22, 190);
		const [day, night] = [svg('0 0 48 48', GOLD + SUN), svg('0 0 48 48', SILVER + MOON)];
		const face = (html: string, turn: number) => `<div style="position:absolute;inset:0;backface-visibility:hidden;transform:rotateX(${turn}deg)">${html}</div>`;
		const coin = put(fx, face(dark ? day : night, 0) + face(dark ? night : day, 180), d, d);
		coin.style.transformStyle = 'preserve-3d';
		const land = 0.62;
		coin.animate(
			steps((t) => {
				const k = Math.min(1, t / land);
				const out = Math.max(0, (t - land) / (1 - land));
				// Up from the button, over, and down into the middle, with the new side on top.
				const cx = mix(x, w / 2, k) - d / 2;
				const cy = mix(y, h / 2, k) - Math.sin(k * Math.PI) * h * 0.22 - d / 2;
				return { opacity: 1 - out ** 2, transform: `translate(${px(cx)}, ${px(cy)}) perspective(${px(d * 5)}) scale(${(mix(0.25, 1, Math.min(1, k * 1.6)) + out * 0.8).toFixed(3)}) rotateX(${(900 * k).toFixed(1)}deg)` };
			}),
			{ duration: 1300, fill: 'both' }
		);
		const reach = reachOf(w / 2, h / 2, w, h) * 1.02;
		return move('new', steps((t) => ({ clipPath: `circle(${px(reach * Math.max(0, (t - land) / (1 - land)) ** 1.5)} at ${px(w / 2)} ${px(h / 2)})` })), 1300);
	}
};

/** Play one effect; the animation that ends last. */
export const playEffect = (id: Exclude<EffectId, 'none'>, s: Stage): Animation => all[id](s);
