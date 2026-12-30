// Settings: nothing typed or shown once gets lost, and no page stays blank. Made-up data only.
import { beforeEach, expect, test, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
const nav = vi.hoisted(() => ({ before: [] as any[], params: { section: 'people' } as any }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: (f: any) => nav.before.push(f), afterNavigate: vi.fn(), replaceState: vi.fn(), pushState: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/settings/people'), params: nav.params, status: 200, state: {} } }));
import { setTransport } from '#lib/p2/client.ts';
import { settings } from './state.svelte.ts';
import { store } from '#lib/store.svelte.ts';
import RulesCard from '#lib/shell/RulesCard.svelte';
import SecurityCard from '#lib/shell/SecurityCard.svelte';
import CommandPalette from '#lib/shell/CommandPalette.svelte';
import Calendar from './Calendar.svelte';
import Look from './Look.svelte';
import Section from '../../routes/settings/[section]/+page.svelte';
import { toggleAmounts } from '#lib/prefs.ts';
import { findSettings } from './index.ts';

const J = (b: any, status = 200) => new Response(JSON.stringify(b), { status });
const rule = (id: string, name: string, added_after?: string) => ({ id, name, position: 0, enabled: true, matches: 1, rule: { cond: { payee_contains: [name + 'shop'], ...(added_after ? { added_after } : {}) }, act: { reviewed: true } } });
let sent: any[] = [];
function rules(list: any[]) {
	setTransport(async (u, o: any) => {
		if (o?.method === 'POST' || o?.body) sent.push({ u, body: o.body ? JSON.parse(o.body) : null });
		return J(String(u).includes('/preview') ? { matches: 1, protected: 0, examples: [] } : String(u).includes('/views/rules') ? { rules: list } : {});
	});
}
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
const text = () => document.body.textContent ?? '';
const btn = (t: string) => [...document.querySelectorAll('button')].find((b) => b.textContent?.trim() === t) as HTMLButtonElement;
/** A tap on the rule, then on Change. */
const change = (n: string) => {
	const row = [...document.querySelectorAll<HTMLElement>('button.main')].find((b) => b.textContent?.includes(n))!;
	if (row.getAttribute('aria-expanded') !== 'true') row.click();
	flushSync();
	document.querySelector<HTMLElement>(`[aria-label="Change ${n}"]`)!.click();
	flushSync();
};
const nameField = () => document.querySelector('input[maxlength="80"]') as HTMLInputElement;
const type = (el: HTMLInputElement, v: string) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })); flushSync(); };
let mounted: any[] = [];
const put = (c: any, props: any = {}) => { const m = mount(c, { target: document.body, props }); mounted.push(m); flushSync(); return m; };
beforeEach(() => { for (const m of mounted) unmount(m); mounted = []; document.body.innerHTML = ''; nav.before.length = 0; sent = []; settings.me = null; settings.cal = null; store.toasts = [] as any; });

test('a changed draft is not thrown away by a tap on another rule', async () => {
	rules([rule('a', 'Milk'), rule('b', 'Rent')]);
	put(RulesCard);
	await vi.waitFor(() => expect(text()).toContain('Milk'));
	change('Milk');
	type(nameField(), 'Milk and curd, a long name');
	expect(nameField().value).toContain('curd');
	change('Rent');
	const kept = nameField().value.includes('curd');
	const asked = /not saved|without saving/i.test(text() + JSON.stringify(store.toasts));
	expect({ keptOrAsked: kept || asked }).toEqual({ keptOrAsked: true });
});

test('a change of only "Works on" is a change: Cancel asks', async () => {
	rules([rule('a', 'Milk')]);
	put(RulesCard);
	await vi.waitFor(() => expect(text()).toContain('Milk'));
	change('Milk');
	const seg = [...document.querySelectorAll('button, input, label')].find((b) => b.textContent?.trim() === 'New payments only') as HTMLElement;
	expect(seg).toBeTruthy();
	seg.click(); flushSync();
	btn('Cancel').click(); flushSync();
	expect(text()).toContain('Your changes are lost.');
	expect(document.querySelector('#rule-form')).toBeTruthy();
});

test('staying after the question of the browser: the next link still warns', async () => {
	rules([rule('a', 'Milk')]);
	put(RulesCard);
	await vi.waitFor(() => expect(text()).toContain('Milk'));
	change('Milk');
	type(nameField(), 'Milk and curd');
	const guard = nav.before[0];
	const go = (willUnload: boolean) => { const cancel = vi.fn(); guard({ willUnload, cancel }); return cancel.mock.calls.length; };
	expect(go(true)).toBe(1); // reload; the browser asks, the user picks "Stay"
	expect(go(false)).toBe(1); // then a tap on a link in the app
});

test('backup codes are not lost without a word when another section opens', async () => {
	settings.me = { username: 'asha', role: 'user', totp: false };
	setTransport(async (u) => J(String(u).includes('/totp/begin') ? { secret: 'ABC', uri: 'otpauth://x', qr: { size: 21, path: 'M0 0h1v1h-1z' } } : String(u).includes('/totp/confirm') ? { backup_codes: ['AAAA-BBBB'] } : { username: 'asha', role: 'user', totp: true }));
	const c = put(SecurityCard);
	btn('Turn on').click();
	await vi.waitFor(() => expect(document.querySelectorAll('.boxes input').length).toBe(6));
	const b = [...document.querySelectorAll('.boxes input')] as HTMLInputElement[];
	'123456'.split('').forEach((d, i) => { b[i].value = d; b[i].dispatchEvent(new Event('input', { bubbles: true })); flushSync(); });
	await vi.waitFor(() => expect(text()).toContain('AAAA-BBBB'));
	const warned = nav.before.some((f) => { const cancel = vi.fn(); f({ willUnload: false, cancel }); return cancel.mock.calls.length > 0; });
	mounted = []; unmount(c); put(SecurityCard);
	expect({ warnedOrStillThere: warned || text().includes('AAAA-BBBB') }).toEqual({ warnedOrStillThere: true });
});

test('Ctrl+K finds "Invite someone" for an admin who did not open Settings yet', async () => {
	(HTMLDialogElement.prototype as any).showModal ??= function () { this.open = true; };
	const asked: string[] = [];
	setTransport(async (u) => { asked.push(String(u)); return J({ username: 'asha', role: 'admin', totp: false }); });
	put(CommandPalette);
	window.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, bubbles: true })); flushSync();
	type(document.querySelector('[aria-label="Command"]') as HTMLInputElement, 'invite');
	await wait(200); flushSync();
	expect(text()).toContain('Search transactions for'); // the list works
	expect(text()).toContain('Invite someone');
});

test('the calendar does not say "did not load" while it loads', () => {
	setTransport(() => new Promise(() => {}));
	settings.load();
	put(Calendar);
	expect(text()).not.toContain('did not load');
});

test('People says something when the session did not load', async () => {
	setTransport(async () => { throw new TypeError('Failed to fetch'); });
	settings.load();
	put(Section);
	await wait(100); flushSync();
	expect(text().trim()).not.toBe('');
});

test('the Hide amounts switch follows the H key', () => {
	put(Look);
	const sw = document.querySelector('#hide [role="switch"]')!;
	const was = sw.getAttribute('aria-checked');
	toggleAmounts(); flushSync(); // what the H key does
	const now = sw.getAttribute('aria-checked');
	toggleAmounts();
	expect(now).not.toBe(was);
});

test('a setting that the search finds is on its page', () => {
	put(Look);
	const missing = findSettings('look').filter((s) => s.section === 'look' && s.at && !document.getElementById(s.at)).map((s) => s.name);
	expect(missing).toEqual([]);
});
