import { api } from '#lib/api.ts';
import { store } from '#lib/store.svelte.ts';

/** The hidden switch for the owner's own features. True: the server said yes. */
export async function setDeveloper(on: boolean, modules?: Record<string, boolean>): Promise<boolean> {
	try {
		const r = await api.post<{ developer: boolean; modules?: Record<string, boolean> }>('/developer', modules ? { modules } : { enabled: on });
		store.developer = r.developer;
		store.modules = r.modules ?? {};
		store.refresh(true);
		return r.developer === on;
	} catch (e) {
		store.toast((e as Error).message, 'debit');
		return false;
	}
}
