// Dark is the default (DESIGN.md §1). The choice is kept per device; app.html
// applies it before the first paint, so the page never flashes.

export type Theme = 'dark' | 'light';
const KEY = 'pw-theme';

export const theme = $state({ value: 'dark' as Theme });

export function loadTheme() {
	theme.value = localStorage.getItem(KEY) === 'light' ? 'light' : 'dark';
}

export function setTheme(t: Theme) {
	theme.value = t;
	localStorage.setItem(KEY, t);
	document.documentElement.dataset.theme = t;
	const meta = document.querySelector('meta[name="theme-color"]');
	meta?.setAttribute('content', t === 'light' ? '#8f1c1c' : '#3d0f12');
}
