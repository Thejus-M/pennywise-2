// Every "open this payment" link of the app comes here.
import { goto } from '$app/navigation';
import { store } from './store.svelte.ts';

export function openTransaction(id: string) {
	store.showTransaction(id);
	if (location.pathname !== '/transactions') void goto('/transactions');
}
