// Work that is not saved: the first try to leave the page only says so, the second one leaves.
import { beforeNavigate } from '$app/navigation';
import { store } from './store.svelte.ts';

/** Call it while the component starts. The answer: may another action of the page drop the work now? */
export function leaveGuard(dirty: () => boolean, say: string, id: string): () => boolean {
	let warned = 0;
	const letGo = () => {
		if (!dirty()) return true;
		if (Date.now() - warned < 6000) {
			warned = 0;
			return true;
		}
		warned = Date.now();
		store.toast(say, 'debit', undefined, id);
		return false;
	};
	// Leaving the app: the browser asks.
	beforeNavigate((nav) => {
		if (nav.willUnload ? dirty() : !letGo()) nav.cancel();
	});
	return letGo;
}
