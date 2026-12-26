// The sections of Settings, and every setting with the words people use for it. The index, the search on
// the page and Ctrl+K read this one list.
import type { IconName } from '#lib/ui/Icon.svelte';

export type SectionId = 'look' | 'banks' | 'rules' | 'cleanup' | 'ai' | 'calendar' | 'app' | 'security' | 'people' | 'about' | 'pages' | 'records' | 'advanced' | 'developer';
export type Section = { id: SectionId; name: string; icon: IconName; only?: 'admin' | 'developer'; /** Not in the list: only a search or a link leads to it. */ quiet?: boolean; /** The section that leads to it. */ under?: SectionId };
export const SECTIONS: Section[] = [
	{ id: 'look', name: 'Look', icon: 'eye' },
	{ id: 'banks', name: 'Banks', icon: 'bank' },
	{ id: 'rules', name: 'Rules', icon: 'rule' },
	{ id: 'cleanup', name: 'Clean up', icon: 'sparkle' },
	{ id: 'ai', name: 'Local AI', icon: 'clock' },
	{ id: 'calendar', name: 'Calendar', icon: 'calendar' },
	{ id: 'app', name: 'App and offline', icon: 'phone' },
	{ id: 'security', name: 'Security', icon: 'lock' },
	{ id: 'people', name: 'People', icon: 'users', only: 'admin' },
	{ id: 'advanced', name: 'Advanced', icon: 'grid' },
	{ id: 'about', name: 'Privacy and about', icon: 'info' },
	{ id: 'pages', name: 'More pages', icon: 'layers' },
	{ id: 'records', name: 'Fetch records', icon: 'clock', quiet: true, under: 'about' },
	{ id: 'developer', name: 'Developer', icon: 'hash', only: 'developer' }
];

/** Pages that are used now and then: they are here and in Ctrl+K, not in the side bar. */
export const PAGES: { href: string; name: string; icon: IconName; help: string; words: string }[] = [
	{ href: '/items', name: 'Items', icon: 'tag', help: 'Prices of what you buy, shop by shop', words: 'goods products price compare cheaper grocery' },
	{ href: '/people', name: 'People', icon: 'users', help: 'Who owes you, and every split', words: 'friends owe owed split settle contacts names' },
	{ href: '/vehicles', name: 'Vehicles', icon: 'car', help: 'Petrol and costs of each vehicle', words: 'petrol fuel bike car scooter km mileage' },
	{ href: '/activity', name: 'Activity', icon: 'undo', help: 'Every change, with Undo', words: 'history undo changes log mistake' }
];
export type Step = { name: string; href: string };
/** The way to a page from the menu, without the page itself: it stands over the title. */
export function wayTo(path: string): Step[] {
	const [, top, part] = path.split('/');
	const set: Step = { name: 'Settings', href: '/settings' };
	const sec = (id?: SectionId): Step[] => SECTIONS.filter((s) => s.id === id).map((s) => ({ name: s.name, href: `/settings/${s.id}` }));
	if (top === 'settings') return part ? [set, ...sec(SECTIONS.find((s) => s.id === part)?.under)] : [];
	const more = PAGES.find((p) => p.href === '/' + top);
	if (more) return [set, ...sec('pages'), ...(part ? [{ name: more.name, href: more.href }] : [])];
	if (part && top === 'trips') return [{ name: 'Trips', href: '/trips' }];
	if (part && top === 'split') return [{ name: 'Transactions', href: '/transactions' }];
	return [];
}
export const onMorePage = (path: string): boolean => PAGES.some((p) => path.startsWith(p.href));

/** `at`: the id of the row on the page of the section. */
export type Setting = { name: string; section: SectionId; words: string; at?: string; /** Only on a touch screen. */ touch?: boolean; /** A page of the app, not a setting. */ href?: string };
export const SETTINGS: Setting[] = [
	{ name: 'Theme', section: 'look', at: 'theme', words: 'dark light night day colour color black white mode' },
	{ name: 'Theme effect', section: 'look', at: 'theme-effect', words: 'animation coin balloon receipt ledger jar flip splash preview' },
	{ name: 'Accent colour', section: 'look', at: 'accent', words: 'color blue teal violet purple pink amber orange theme' },
	{ name: 'Text size', section: 'look', at: 'size', words: 'font big small large zoom letters' },
	{ name: 'Hide amounts', section: 'look', at: 'hide', words: 'blur private privacy money numbers eye' },
	{ name: 'Vibration on taps', section: 'look', at: 'vibration', words: 'haptic buzz shake touch', touch: true },
	{ name: 'Add a bank', section: 'banks', at: 'add-bank', words: 'sbi hdfc icici axis indmoney new account connect' },
	{ name: 'Bank login', section: 'banks', words: 'user id customer password otp qr captcha security question answers sbi hdfc icici axis' },
	{ name: 'Fetch all history', section: 'banks', words: 'old payments statements full past sync' },
	{ name: 'Fetch records', section: 'records', words: 'fetch log error failed what happened steps pictures photos bank page history' },
	{ name: 'Remove a bank', section: 'banks', words: 'delete disconnect forget login' },
	{ name: 'Read the credit card too', section: 'banks', words: 'axis card' },
	{ name: "Paste the code from this PC's clipboard", section: 'banks', words: 'otp sms copy' },
	{ name: 'Tell me to fetch after', section: 'banks', at: 'fetch-after', words: 'stale old remind reminder days grey dot' },
	{ name: 'Rules', section: 'rules', words: 'automatic category payee when then sort' },
	{ name: 'Add a rule', section: 'rules', at: 'add-rule', words: 'new automatic category trip reviewed' },
	{ name: 'Payments saved twice', section: 'cleanup', at: 'copies', words: 'duplicate copy double same fix' },
	{ name: 'Find transfers', section: 'cleanup', at: 'transfers', words: 'own accounts moved money between' },
	{ name: 'How long the AI takes', section: 'ai', at: 'usual', words: 'time seconds minutes model llm gemma ollama speed slow list log reader generate' },
	{ name: 'Card due dates in your calendar', section: 'calendar', words: 'feed google iphone reminder subscribe ics link bill' },
	{ name: 'Install the app', section: 'app', words: 'home screen icon pwa phone window' },
	{ name: 'Saved for offline use', section: 'app', words: 'no internet photos cache storage' },
	{ name: 'Change the password', section: 'security', at: 'password', words: 'login pin secret' },
	{ name: 'Lock after leaving the app', section: 'security', at: 'auto-lock', words: 'log out logout auto lock timeout close closing seconds minutes screen' },
	{ name: 'Fingerprint', section: 'security', at: 'fingerprint', words: 'finger face biometric passkey unlock vault screen lock' },
	{ name: 'Two-step codes', section: 'security', at: 'two-step', words: '2fa totp otp authenticator backup codes' },
	{ name: 'Sign out other devices', section: 'security', at: 'devices', words: 'lost phone sessions log out logout everywhere' },
	{ name: 'Home server for the AI', section: 'advanced', at: 'ai_home', words: 'llm model llama qwen address key url server wait busy' },
	{ name: 'Model on this computer', section: 'advanced', at: 'ai_model', words: 'llm ollama gemma think local ai width time' },
	{ name: 'Film posters', section: 'advanced', at: 'poster_auto', words: 'movie poster media server wikipedia picture' },
	{ name: 'Cut product photos', section: 'advanced', at: 'item_cut', words: 'item pictures crop bill' },
	{ name: 'Longest bank fetch', section: 'advanced', at: 'fetch_minutes', words: 'time limit timeout' },
	{ name: 'Bills from the old Pennywise', section: 'advanced', at: 'widget_import', words: 'widget import receipts' },
	{ name: 'Lock an unused vault', section: 'advanced', at: 'lock_minutes', words: 'idle timeout server minutes' },
	{ name: 'Fixed limits', section: 'advanced', at: 'fixed', words: 'limit maximum days refund transfer photo size attempts' },
	{ name: 'Invite someone', section: 'people', at: 'invite', words: 'new user family link person add' },
	{ name: 'Turn off a login', section: 'people', words: 'disable block user' },
	{ name: "Erase a person's data", section: 'people', words: 'delete clear wipe' },
	{ name: 'What leaves this PC', section: 'about', words: 'privacy telemetry internet data sent' },
	{ name: 'Version', section: 'about', words: 'about update schema number' },
	...PAGES.map(({ name, href, words }) => ({ name, href, words, section: 'pages' as const }))
];

const norm = (s: string) => s.toLowerCase().normalize('NFKD').replace(/[^a-z0-9 ]/g, '');
/** Settings that have every typed word at the start of one of their words; a match in the name comes first. */
export function findSettings(q: string, sections: Section[] = SECTIONS): Setting[] {
	const asked = norm(q).split(' ').filter(Boolean);
	if (!asked.length) return [];
	const open = new Set(sections.map((s) => s.id));
	const has = (text: string, w: string) => norm(text).split(' ').some((x) => x.startsWith(w));
	const touch = typeof matchMedia !== 'undefined' && matchMedia('(pointer: coarse)').matches;
	return SETTINGS.filter((s) => open.has(s.section) && (!s.touch || touch))
		.map((s) => {
			const section = SECTIONS.find((x) => x.id === s.section)!.name;
			if (asked.every((w) => has(s.name, w))) return { s, at: 0 };
			return { s, at: asked.every((w) => has(`${s.name} ${s.words} ${section}`, w)) ? 1 : -1 };
		})
		.filter((x) => x.at >= 0)
		.sort((a, b) => a.at - b.at)
		.map((x) => x.s);
}
export const settingHref = (s: Setting) => s.href ?? `/settings/${s.section}${s.at ? '#' + s.at : ''}`;
