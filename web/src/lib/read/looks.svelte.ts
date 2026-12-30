// The first look at new bills, on this device: one photo after the other, for a bill that waits here and for
// one that the server has and did not read yet. It lives only while the page is open. Nothing of it is saved
// as the bill: the server's reading takes its place.
import { isPdf } from '#lib/pdf.ts';
import { isoDay } from '#lib/format.ts';
import { guess, type Guess, type Paid } from './guess.ts';
import { itemsOf, type Paper } from './items.ts';
import { hasModels, NO_READER, readHere } from './here.ts';

export type Look = { state: 'wait' | 'read' | 'done' | 'none'; name: string; first: Guess | null; /** Its items, to share out now. */ paper?: Paper; /** Why there is no first look. */ why: string };
/** One photo. `lines` and `keep`: what this device read before (a waiting photo keeps it, encrypted). */
export type Ask = { file: () => Promise<File | null>; paid: () => Paid[]; lines?: () => Promise<string | null>; keep?: (lines: string) => Promise<void> };
type Job = Ask & { id: string };

class Looks {
	at = $state<Record<string, Look>>({});
	/** The switch "Read bills on this device": the reader is here. */
	on = $state(false);
	#jobs: Job[] = [];
	/** The photo of each bill that was looked at here: the split page shows it beside the items. */
	#files: Record<string, Ask['file']> = {};
	/** The photo on this device, or null. */
	photo(id: string): Promise<File | null> {
		return this.#files[id]?.() ?? Promise.resolve(null);
	}
	#busy = false;

	async check(): Promise<boolean> {
		const now = await hasModels();
		// It just came: what could not be read without it gets its turn.
		if (now) for (const [id, l] of Object.entries(this.at)) if (l.why === NO_READER) delete this.at[id];
		return (this.on = now);
	}
	add(id: string, ask: Ask) {
		if (this.at[id]) return;
		this.at[id] = { state: 'wait', name: '', first: null, why: '' };
		this.#jobs.push({ ...ask, id });
		this.#files[id] = ask.file;
		void this.#run();
	}
	/** The photo went to the server: what was seen of it goes on under the server's id. */
	move(from: string, to: string) {
		const l = this.at[from];
		if (!l) return;
		delete this.at[from];
		this.at[to] = l;
		if (this.#files[from]) [this.#files[to], this.#files[from]] = [this.#files[from], undefined!];
		for (const j of this.#jobs) if (j.id === from) [j.id, j.keep] = [to, undefined];
	}
	drop(id: string) {
		delete this.at[id];
		delete this.#files[id];
		this.#jobs = this.#jobs.filter((j) => j.id !== id);
	}
	/** Another user can come next: nothing of this one stays. */
	clear() {
		this.at = {};
		this.#jobs = [];
		this.#files = {};
	}

	async #run() {
		if (this.#busy) return;
		this.#busy = true;
		try {
			for (let j = this.#jobs[0]; j; j = this.#jobs[0]) await this.#one(j);
		} finally {
			this.#busy = false;
		}
	}
	async #one(j: Job) {
		// The job can get another id, or be dropped, while it runs.
		const here = () => this.#jobs.includes(j);
		const set = (l: Partial<Look>) => { if (here() && this.at[j.id]) this.at[j.id] = { ...this.at[j.id], ...l }; };
		try {
			const file = await j.file();
			if (!file) return set({ state: 'none', why: 'The photo is not on this device any more.' });
			set({ state: 'read', name: file.name });
			const kept = await j.lines?.();
			const lines: string[] = kept ? JSON.parse(kept) : await readHere(file);
			const first = guess(lines, isoDay(new Date(file.lastModified || Date.now()).toISOString()), j.paid(), !isPdf(file));
			if (!kept && lines.length && here()) await j.keep?.(JSON.stringify(lines));
			const some = first.total != null || first.shop || first.date;
			const paper = itemsOf(lines);
			set(some || paper.items.length ? { state: 'done', first, paper } : { state: 'none', why: lines.length ? 'No shop, day or total was found in the text.' : 'No text was found in the photo.' });
		} catch (e) {
			set({ state: 'none', why: (e as Error).message || 'This device could not read it.' });
		} finally {
			this.#jobs = this.#jobs.filter((x) => x !== j);
		}
	}
}
export const looks = new Looks();
