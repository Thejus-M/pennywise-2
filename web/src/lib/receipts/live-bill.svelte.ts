// Follows one photo while the model reads it. The bill's own card and the pop-up on every page use it.
import { billLive } from '#lib/p2/bridge.ts';
import { store } from '#lib/store.svelte.ts';
import { readWords, type ReadLive } from './read-status.ts';

/** Call it in a component; `id` may change. */
export class LiveBill {
	live = $state.raw<ReadLive | null>(null);
	lost = $state(false);
	#got = $state(0);
	#now = $state(0);
	/** The seconds go on between two answers of the server. */
	words = $derived.by(() => (this.live ? readWords({ ...this.live, seconds: (this.live.seconds ?? 0) + Math.max(0, Math.floor((this.#now - this.#got) / 1000)) }) : null));
	constructor(id: () => string) {
		$effect(() => {
			const mine = id();
			this.live = null;
			if (!mine) return;
			let stop = false;
			let gone = 0;
			let timer: ReturnType<typeof setTimeout>;
			const ask = async () => {
				if (!document.hidden) {
					try {
						const l = await billLive(mine);
						if (stop) return;
						this.lost = false;
						// Done: the bill itself comes with the next data. One empty answer can be the moment between two steps.
						if (l) [this.live, this.#got, gone] = [l as ReadLive, Date.now(), 0];
						else if (++gone === 2) void store.refresh(true);
					} catch {
						if (stop) return;
						this.lost = true;
					}
				}
				timer = setTimeout(ask, this.lost || gone > 2 ? 5000 : 1000);
			};
			void ask();
			const clock = setInterval(() => (this.#now = Date.now()), 1000);
			return () => {
				stop = true;
				clearTimeout(timer);
				clearInterval(clock);
			};
		});
	}
}
