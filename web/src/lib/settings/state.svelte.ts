// What the index of Settings says beside each section. One small read of each; an answer that does not
// come leaves its place empty.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { p2 } from '#lib/p2/client.ts';
import { store } from '#lib/store.svelte.ts';
import { SECTIONS, type SectionId } from './index.ts';

class SettingsState {
	me = $state<{ username: string; role: string; totp: boolean } | null>(null);
	cal = $state<{ enabled: boolean; token: string | null; amounts: boolean } | null>(null);
	/** A read that did not come: the page says so. */
	failed = $state<{ me?: boolean; cal?: boolean }>({});
	rules = $state<{ on: number; all: number } | null>(null);
	theme = $state('system');
	sections = $derived(SECTIONS.filter((s) => (s.only === 'admin' ? this.me?.role === 'admin' : s.only === 'developer' ? store.developer : true)));

	loadMe = async () => {
		this.failed.me = false;
		try {
			this.me = await p2<any>('/auth/session');
		} catch {
			this.failed.me = !this.me;
		}
	};
	load() {
		this.loadMe();
		this.failed.cal = false;
		p2<any>('/calendar').then((c) => (this.cal = c)).catch(() => (this.failed.cal = true));
		p2<any>('/views/rules').then((r) => this.setRules(r.rules ?? [])).catch(() => null);
	}
	setRules(all: { enabled: boolean }[]) {
		this.rules = { on: all.filter((r) => r.enabled).length, all: all.length };
	}
	/** The words at the right of a section; `ask`: it needs the user. */
	says(id: SectionId): { text: string; ask?: boolean } {
		const logins = store.banks.filter((b: any) => b.installed && !b.configured).length;
		const ready = store.banks.filter((b: any) => b.installed && b.configured).length;
		switch (id) {
			case 'look':
				return { text: { system: 'System', dark: 'Dark', light: 'Light' }[this.theme] ?? '' };
			case 'banks':
				return logins ? { text: `${logins} ${logins === 1 ? 'needs' : 'need'} a login`, ask: true } : { text: ready ? `${ready} ready` : '' };
			case 'rules':
				return { text: this.rules?.all ? `${this.rules.on} on` : '' };
			case 'cleanup':
				return store.copiesLeft.length ? { text: `${store.copiesLeft.length} to check`, ask: true } : { text: '' };
			case 'calendar':
				return { text: this.cal ? (this.cal.enabled ? 'On' : 'Off') : '' };
			case 'security':
				return { text: this.me ? `Two-step ${this.me.totp ? 'on' : 'off'}` : '' };
			default:
				return { text: '' };
		}
	}
}
export const settings = new SettingsState();
