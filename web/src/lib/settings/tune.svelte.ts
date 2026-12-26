// The values that the server keeps for this person (and, for an admin, for everybody). The server says which
// there are, on which page of Settings each one is, and what fits (crates/server/src/tune.rs).
import { p2 } from '#lib/p2/client.ts';
import { store } from '#lib/store.svelte.ts';

export type Value = string | number | boolean | null;
export type One = { key: string; page: string; group: string; fine: boolean; name: string; help: string; kind: 'switch' | 'number' | 'text' | 'secret' | 'module'; value: Value; default: Value; least?: number; most?: number; unit?: string };
type All = { settings: One[]; fixed: { name: string; value: string }[]; demo?: boolean };

/** These say something only while the home server is on. */
const OF_HOME = ['home_url', 'home_key', 'ai_photo_models', 'ai_wait', 'ai_quiet'];
export const changed = (s: One) => s.default !== null && s.value !== s.default;

class Tune {
	all = $state<All | null>(null);
	failed = $state(false);
	saving = $state('');
	/** Goes up when a value of the home server changed: what it has is asked again. */
	home = $state(0);

	load = async () => {
		this.failed = false;
		try {
			this.all = await p2<All>('/tune');
		} catch {
			this.failed = !this.all;
		}
	};
	/** The row to show for a key: the values of the home server are away while it is off. */
	rowOf(key: string): string {
		return OF_HOME.includes(key) && this.value('ai_home') === false ? 'ai_home' : key;
	}
	value(key: string): Value | undefined {
		return this.all?.settings.find((s) => s.key === key)?.value;
	}
	/** The groups of one page, with what is folded under "Fine tuning". */
	groups(page: string) {
		const rows = (this.all?.settings ?? []).filter((s) => s.page === page && (this.value('ai_home') !== false || !OF_HOME.includes(s.key)));
		return [...new Set(rows.map((s) => s.group))].map((name) => {
			const of = rows.filter((s) => s.group === name);
			return { name, rows: of.filter((s) => !s.fine), fine: of.filter((s) => s.fine) };
		});
	}
	/** False: the server refused it. */
	async put(s: One, value: Value): Promise<boolean> {
		if (value === s.value && s.kind !== 'secret') return true;
		this.saving = s.key;
		try {
			this.all = await p2<All>('/tune', { body: { key: s.key, value } });
			store.toast('Saved. It counts from the next job on.', 'credit');
			if (s.key.startsWith('home_') || s.key === 'ai_photo_models') this.home++;
			return true;
		} catch (e) {
			store.toast((e as Error).message, 'debit');
			return false;
		} finally {
			this.saving = '';
		}
	}
}
export const tune = new Tune();

/** The question before a module sends something out for the first time (NetAsk.svelte shows it). */
class Net {
	ask = $state.raw<{ one: One; done: (yes: boolean | null) => void } | null>(null);
	private later = new Set<string>();
	/** May this module go out? Asks when nobody was asked yet. `quiet`: the page wants it, no tap of the
	 *  user: "Not now" then counts for this visit. */
	async may(key: 'net_films' | 'net_vehicles', quiet = false): Promise<boolean> {
		if (!tune.all) await tune.load();
		// The demo asks no internet, and the server says so when the user presses the button.
		if (tune.all?.demo) return !quiet;
		const one = tune.all?.settings.find((s) => s.key === key);
		if (!one || one.value === true) return !!one;
		if (quiet && (one.value === false || this.later.has(key) || this.ask)) return false;
		this.ask?.done(null);
		const yes = await new Promise<boolean | null>((ok) => (this.ask = { one, done: (y) => ((this.ask = null), ok(y)) }));
		if (yes === null) this.later.add(key);
		else if (!(await tune.put(one, yes))) return false;
		return yes === true;
	}
}
export const net = new Net();
