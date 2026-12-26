// The new Settings: every value of the server has its place, folds open for a search, the old page leads on.
import { beforeEach, expect, test, vi } from 'vitest';
import { readFileSync } from 'node:fs';
import { flushSync, mount, unmount } from 'svelte';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/settings'), params: {}, status: 200, state: {} } }));
import { setTransport } from '#lib/p2/client.ts';
import { GROUPS, SECTIONS, SETTINGS, fromAdvanced } from './index.ts';
import { settings } from './state.svelte.ts';
import { tune } from './tune.svelte.ts';
import SettingsNav from './SettingsNav.svelte';
import Models from './Models.svelte';
import Banks from './Banks.svelte';
import Internet from './Internet.svelte';
import Server from './Server.svelte';

/** The list as the server has it: key, page, fine. */
const rust = readFileSync('../crates/server/src/tune.rs', 'utf8');
const places = Object.fromEntries([...rust.matchAll(/const (\w+): Place = \("(\w+)", "([^"]+)"\)/g)].map((m) => [m[1], [m[2], m[3]]]));
const fineKeys = rust.match(/const FINE[^=]*= &\[([^\]]*)\]/)![1];
const SPECS = [...rust.matchAll(/^ {4}Spec\("(\w+)", (\w+), "([^"]+)"/gm)].map(([, key, at, name]) => ({ key, page: places[at][0], group: places[at][1], fine: fineKeys.includes(`"${key}"`), name, help: '', kind: 'switch', value: true, default: true }));

let app: any;
const put = (c: any, props: any = {}) => { app = mount(c, { target: document.body, props }); flushSync(); };
beforeEach(() => {
	if (app) unmount(app);
	app = null;
	document.body.innerHTML = '';
	tune.all = null;
	setTransport(async (u) => new Response(JSON.stringify(String(u).includes('/tune') ? { settings: SPECS, fixed: [] } : String(u).includes('/views/banks') ? { banks: [] } : { home: null, here: [] })));
});
test('every value of the server shows on one page of Settings, and a search leads to that page', async () => {
	expect(SPECS.length).toBeGreaterThan(18);
	const seen: string[] = [];
	for (const [page, part] of [['ai', Models], ['banks', Banks], ['server', Server], ['internet', Internet]] as const) {
		put(part);
		await vi.waitFor(() => expect(document.querySelectorAll('.row[id]').length).toBeGreaterThan(0));
		const here = SPECS.filter((s) => document.getElementById(s.key)).map((s) => s.key);
		for (const s of SETTINGS) if (s.at && SPECS.some((x) => x.key === s.at) && s.section === page) expect(here, s.name).toContain(s.at);
		seen.push(...here);
		unmount(app); app = null;
		document.body.innerHTML = '';
	}
	expect(seen.sort()).toEqual(SPECS.map((s) => s.key).sort());
});
test('what is seldom changed is folded and says how much of it is changed; the home server off hides its values', async () => {
	const list = SPECS.map((s) => (s.key === 'ai_width' ? { ...s, value: false } : s));
	setTransport(async (u) => new Response(JSON.stringify(String(u).includes('/tune') ? { settings: list, fixed: [] } : { home: null, here: [] })));
	put(Models);
	await vi.waitFor(() => expect(document.getElementById('ai_width')).toBeTruthy());
	const fold = document.getElementById('ai_width')!.closest('details')!;
	expect(fold.open).toBe(false);
	expect(fold.querySelector('summary')!.textContent).toBe('Fine tuning · 1 changed');
	tune.all = { settings: list.map((s) => (s.key === 'ai_home' ? { ...s, value: false } : s)) as any, fixed: [] };
	flushSync();
	expect(document.getElementById('home_url')).toBeNull();
	expect(document.getElementById('ai_home')).toBeTruthy();
});
test('a link to the old page "Advanced" goes to the new place', () => {
	expect(fromAdvanced('#ai_width')).toBe('/settings/ai#ai_width');
	expect(fromAdvanced('#lock_minutes')).toBe('/settings/server#lock_minutes');
	expect(fromAdvanced('#fixed')).toBe('/settings/about#fixed');
	expect(fromAdvanced('')).toBe('/settings/ai');
});
test('the list has a heading for each group, and an empty group has none', () => {
	settings.me = { username: 'asha', role: 'user', totp: false };
	put(SettingsNav, { onlogout: () => undefined });
	const heads = () => [...document.querySelectorAll('nav h2')].map((h) => h.textContent);
	expect(heads()).toEqual(GROUPS.filter((g) => g !== 'Server'));
	settings.me = { username: 'asha', role: 'admin', totp: false };
	flushSync();
	expect(heads()).toEqual([...GROUPS]);
	expect(SECTIONS.every((s) => s.quiet || s.help)).toBe(true);
});
test('no bank yet: the records say so, also when the first guess of a bank fails', async () => {
	const { store } = await import('#lib/store.svelte.ts');
	const { default: Records } = await import('./Records.svelte');
	const was = store.banks;
	store.banks = [{ id: 'made-up', label: 'SBI' }] as any;
	setTransport(async (u) => (String(u).includes('/log') ? new Response('{}', { status: 404 }) : new Response('{"banks":[]}')));
	put(Records);
	await vi.waitFor(() => expect(document.body.textContent).toContain('No bank yet'));
	expect(document.body.textContent).not.toContain('did not load');
	store.banks = was;
});
