// The sections of Settings, and every setting with the words people use for it. The index, the search on
// the page and Ctrl+K read this one list.
import type { IconName } from '#lib/ui/Icon.svelte';

export type SectionId = 'look' | 'banks' | 'rules' | 'cleanup' | 'ai' | 'times' | 'calendar' | 'app' | 'security' | 'people' | 'server' | 'about' | 'pages' | 'internet' | 'records' | 'developer';
export const GROUPS = ['This device', 'Money', 'Bills and AI', 'Server', 'More'] as const;
export type Section = { id: SectionId; name: string; icon: IconName; group: (typeof GROUPS)[number]; /** One line under the name. */ help: string; only?: 'admin' | 'developer'; /** Not in the list: only a search or a link leads to it. */ quiet?: boolean; /** The section that leads to it. */ under?: SectionId };
export const SECTIONS: Section[] = [
	{ id: 'look', name: 'Look', icon: 'eye', group: 'This device', help: 'Theme, colour, text size' },
	{ id: 'security', name: 'Security', icon: 'lock', group: 'This device', help: 'Password, fingerprint, lock' },
	{ id: 'app', name: 'App and offline', icon: 'phone', group: 'This device', help: 'Install, saved data' },
	{ id: 'banks', name: 'Banks', icon: 'bank', group: 'Money', help: 'Logins, codes, fetch records' },
	{ id: 'rules', name: 'Rules', icon: 'rule', group: 'Money', help: 'Categories by themselves' },
	{ id: 'cleanup', name: 'Clean up', icon: 'join', group: 'Money', help: 'Saved twice, transfers' },
	{ id: 'calendar', name: 'Calendar', icon: 'calendar', group: 'Money', help: 'Card due dates' },
	{ id: 'ai', name: 'AI and pictures', icon: 'sparkle', group: 'Bills and AI', help: 'What reads your bills' },
	{ id: 'internet', name: 'Internet', icon: 'globe', group: 'Bills and AI', help: 'Modules that send something out' },
	{ id: 'people', name: 'People', icon: 'users', group: 'Server', help: 'Invite, turn off a login', only: 'admin' },
	{ id: 'server', name: 'This server', icon: 'store', group: 'Server', help: 'Values for everybody', only: 'admin' },
	{ id: 'pages', name: 'More pages', icon: 'layers', group: 'More', help: 'Items, People, Vehicles, Categories, Recurring, Activity' },
	{ id: 'about', name: 'Privacy and about', icon: 'info', group: 'More', help: 'Limits, version' },
	{ id: 'developer', name: 'Developer', icon: 'hash', group: 'More', help: 'For the owner', only: 'developer' },
	{ id: 'records', name: 'Fetch records', icon: 'clock', group: 'Money', help: '', quiet: true, under: 'banks' },
	{ id: 'times', name: 'How long the AI takes', icon: 'clock', group: 'Bills and AI', help: '', quiet: true, under: 'ai' }
];
/** Settings had a page "Advanced": where each of its values is now. */
export const fromAdvanced = (hash: string) => {
	const at = hash.replace(/^#/, '');
	const s = SETTINGS.find((x) => x.at === at);
	return `/settings/${s?.section ?? 'ai'}${s ? '#' + at : ''}`;
};

/** Pages that are used now and then: they are here and in Ctrl+K, not in the side bar. */
export const PAGES: { href: string; name: string; icon: IconName; help: string; words: string }[] = [
	{ href: '/items', name: 'Items', icon: 'tag', help: 'Prices of what you buy, shop by shop', words: 'goods products price compare cheaper grocery' },
	{ href: '/people', name: 'People', icon: 'users', help: 'Who owes you, and every split', words: 'friends owe owed split settle contacts names' },
	{ href: '/vehicles', name: 'Vehicles', icon: 'car', help: 'Petrol and costs of each vehicle', words: 'petrol fuel bike car scooter km mileage' },
	{ href: '/categories', name: 'Categories', icon: 'tag', help: 'Add, rename and delete categories', words: 'category subcategory delete remove rename edit labels groups' },
	{ href: '/recurring', name: 'Recurring payments', icon: 'repeat', help: 'Rent, SIPs and subscriptions', words: 'subscription repeat monthly every month emi rent sip mutual fund mf netflix standing' },
	{ href: '/activity', name: 'Activity', icon: 'undo', help: 'Every change, with Undo', words: 'history undo changes log mistake' }
];
/** The main screens and their parts: only for the search (they have their own place in the side bar). */
export const PLACES: { href: string; name: string; words: string }[] = [
	{ href: '/', name: 'Home', words: 'overview start dashboard summary' },
	{ href: '/transactions', name: 'Transactions', words: 'payments spends list upi debit credit search' },
	{ href: '/bills', name: 'Bills and cards', words: 'credit card due pay statement' },
	{ href: '/bills#cards', name: 'Credit cards', words: 'card due bill statement owed pay' },
	{ href: '/bills#limits', name: 'Credit limits', words: 'card limit 30% thirty percent credit score cibil utilisation' },
	{ href: '/trips', name: 'Trips', words: 'travel holiday tour journey group' },
	{ href: '/receipts', name: 'Receipts', words: 'bills photos scan screenshot invoice orders arriving delivery' },
	{ href: '/accounts', name: 'Accounts', words: 'bank balance savings wallet' },
	{ href: '/insights', name: 'Insights', words: 'charts spending trend month category report' },
	{ href: '/#cat-title', name: 'Spending by category', words: 'categories home chart' },
	{ href: '/#pay-title', name: 'Top payees', words: 'merchants most paid shops' },
	{ href: '/#rec-title', name: 'Recent payments', words: 'latest last home' }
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
	{ name: 'Paste the code for one bank', section: 'banks', words: 'sms this bank only' },
	{ name: 'Tell me to fetch after', section: 'banks', at: 'fetch-after', words: 'stale old remind reminder days grey dot' },
	{ name: 'Rules', section: 'rules', words: 'automatic category payee when then sort' },
	{ name: 'Add a rule', section: 'rules', at: 'add-rule', words: 'new automatic category trip reviewed' },
	{ name: 'Payments saved twice', section: 'cleanup', at: 'copies', words: 'duplicate copy double same fix' },
	{ name: 'Find transfers', section: 'cleanup', at: 'transfers', words: 'own accounts moved money between' },
	{ name: 'How long the AI takes', section: 'times', at: 'usual', words: 'time seconds minutes model llm gemma ollama speed slow list log reader generate' },
	{ name: 'Card reminders', section: 'calendar', at: 'reminders', words: 'notification push alert remind due bill pay 30% limit credit score phone' },
	{ name: 'Card due dates in your calendar', section: 'calendar', words: 'feed google iphone reminder subscribe ics link bill' },
	{ name: 'Install the app', section: 'app', words: 'home screen icon pwa phone window' },
	{ name: 'Saved for offline use', section: 'app', words: 'no internet photos cache storage' },
	{ name: 'Read bills on this device', section: 'app', at: 'read-here', words: 'offline no server photo pdf ocr phone local transcribe scan text' },
	{ name: 'Change the password', section: 'security', at: 'password', words: 'login pin secret' },
	{ name: 'Lock after leaving the app', section: 'security', at: 'auto-lock', words: 'log out logout auto lock timeout close closing seconds minutes screen' },
	{ name: 'Fingerprint', section: 'security', at: 'fingerprint', words: 'finger face biometric passkey unlock vault screen lock' },
	{ name: 'Two-step codes', section: 'security', at: 'two-step', words: '2fa totp otp authenticator backup codes' },
	{ name: 'Sign out other devices', section: 'security', at: 'devices', words: 'lost phone sessions log out logout everywhere' },
	{ name: 'Home server for the AI', section: 'ai', at: 'ai_home', words: 'llm model llama qwen address key url server wait busy' },
	{ name: 'Model on this computer', section: 'ai', at: 'ai_model', words: 'llm ollama gemma think local ai width time' },
	{ name: 'Film posters', section: 'internet', at: 'net_films', words: 'movie poster media server wikipedia picture module plugin online' },
	{ name: 'Find a poster by itself', section: 'internet', at: 'poster_auto', words: 'film movie automatic' },
	{ name: 'Vehicle pictures', section: 'internet', at: 'net_vehicles', words: 'car bike photo wikipedia bikewale carwale module plugin online' },
	{ name: 'Cut product photos', section: 'ai', at: 'item_cut', words: 'item pictures crop bill' },
	{ name: 'Longest bank fetch', section: 'server', at: 'fetch_minutes', words: 'time limit timeout' },
	{ name: 'Bills from the old Pennywise', section: 'server', at: 'widget_import', words: 'widget import receipts' },
	{ name: 'Lock an unused vault', section: 'server', at: 'lock_minutes', words: 'idle timeout server minutes' },
	{ name: 'Suggest categories', section: 'ai', at: 'ai_auto', words: 'llm ai guess automatic category by itself' },
	{ name: 'Ask the AI again', section: 'ai', words: 'categories guess better model' },
	{ name: 'Width of a photo for the AI', section: 'ai', at: 'ai_width', words: 'fine tuning resolution pixel size bill' },
	{ name: 'Wait for a busy home server', section: 'ai', at: 'ai_wait', words: 'fine tuning minutes llm queue' },
	{ name: 'Codes from the clipboard', section: 'banks', at: 'otp_clipboard', words: 'otp paste copy sms code' },
	{ name: 'Media server for posters', section: 'server', at: 'poster_media', words: 'fine tuning film movie kodi library' },
	{ name: 'Fixed limits', section: 'about', at: 'fixed', words: 'limit maximum days refund transfer photo size attempts' },
	{ name: 'Invite someone', section: 'people', at: 'invite', words: 'new user family link person add' },
	{ name: 'Turn off a login', section: 'people', words: 'disable block user' },
	{ name: "Erase a person's data", section: 'people', words: 'delete clear wipe' },
	{ name: 'What leaves this PC', section: 'internet', at: 'leaves', words: 'privacy telemetry internet data sent' },
	{ name: 'Version', section: 'about', words: 'about update schema number' },
	...PAGES.map(({ name, href, words }) => ({ name, href, words, section: 'pages' as const })),
	...PLACES.map(({ name, href, words }) => ({ name, href, words, section: 'pages' as const }))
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
			// The very name first ("Categories" is the page, before "AI categories"), then words in the name.
			if (norm(s.name) === asked.join(' ')) return { s, at: -0.5 };
			if (asked.every((w) => has(s.name, w))) return { s, at: 0 };
			return { s, at: asked.every((w) => has(`${s.name} ${s.words} ${section}`, w)) ? 1 : -1 };
		})
		.filter((x) => x.at >= -0.5)
		.sort((a, b) => a.at - b.at)
		.map((x) => x.s);
}
export const settingHref = (s: Setting) => s.href ?? `/settings/${s.section}${s.at ? '#' + s.at : ''}`;
