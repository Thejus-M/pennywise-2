// Haptic feedback (DESIGN.md §7). Android browsers vibrate; iPhone has no web
// vibration, so every caller also shows a visual press state.

const PATTERNS = {
	tap: 8,
	select: 12,
	success: [12, 40, 18],
	warn: [30, 60, 30]
} as const;

export type Haptic = keyof typeof PATTERNS;

const KEY = 'pw-haptics';

export function hapticsOn(): boolean {
	if (typeof localStorage === 'undefined') return false;
	return localStorage.getItem(KEY) !== 'off';
}

export function setHaptics(on: boolean) {
	localStorage.setItem(KEY, on ? 'on' : 'off');
}

export function buzz(kind: Haptic) {
	if (!hapticsOn() || typeof navigator === 'undefined' || !('vibrate' in navigator)) return;
	if (matchMedia('(prefers-reduced-motion: reduce)').matches) return;
	try {
		navigator.vibrate(PATTERNS[kind] as number | number[]);
	} catch {
		/* some browsers throw before a user gesture */
	}
}
