<script lang="ts">
	// Card reminders on this phone: a push from the server, also when the app is closed.
	// The texts name no bank, card or amount.
	import Button from '#lib/ui/Button.svelte';
	import Switch from '#lib/ui/Switch.svelte';
	import { p2 } from '#lib/p2/client.ts';
	import { store } from '#lib/store.svelte.ts';

	const can = typeof window !== 'undefined' && 'serviceWorker' in navigator && 'PushManager' in window && 'Notification' in window;
	let on = $state(false);
	let busy = $state(false);
	$effect(() => {
		if (!can) return;
		void navigator.serviceWorker.ready.then((r) => r.pushManager.getSubscription()).then((s) => (on = !!s && Notification.permission === 'granted'));
	});
	const key = (b64: string) => {
		const s = atob(b64.replace(/-/g, '+').replace(/_/g, '/') + '='.repeat((4 - (b64.length % 4)) % 4));
		return Uint8Array.from(s, (c) => c.charCodeAt(0));
	};
	async function set(want: boolean) {
		busy = true;
		try {
			const reg = await navigator.serviceWorker.ready;
			let sub = await reg.pushManager.getSubscription();
			if (want) {
				if ((await Notification.requestPermission()) !== 'granted') throw new Error('The browser did not allow notifications. Allow them in its site settings.');
				const { key: k } = await p2<{ key: string }>('/push/key');
				sub ??= await reg.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: key(k) });
				await p2('/push/subscribe', { body: { sub: sub.toJSON(), on: true } });
				store.toast('Reminders come to this device now.', 'credit');
			} else if (sub) {
				await p2('/push/subscribe', { body: { sub: sub.toJSON(), on: false } });
				await sub.unsubscribe();
			}
			on = want;
		} catch (e) {
			store.toast((e as Error).message, 'debit');
		} finally {
			busy = false;
		}
	}
	async function test() {
		await p2('/push/test', { body: {} }).catch((e) => store.toast((e as Error).message, 'debit'));
		store.toast('A test comes in up to 5 minutes.', '');
	}
</script>

<section class="card" aria-labelledby="rem-h" id="reminders">
	<h2 id="rem-h">Card reminders</h2>
	<p class="sub">A bill due in 7 days, tomorrow, and on the day every 5 hours until it is paid. Also when a card, or all cards together, use more than 30% of the limit, and 7 days before such a bill is made. This computer shows them too.</p>
	{#if can}
		<Switch checked={on} disabled={busy || store.offline} label="On this device" onchange={(v: boolean) => set(v)} />
		{#if on}<Button small kind="quiet" onclick={test}>Send a test</Button>{/if}
	{:else}
		<p class="sub">This browser cannot get reminders. On a phone, install the app first.</p>
	{/if}
</section>

<style>
	.sub { color: var(--dim-1); font-size: 13px; margin: 4px 0 8px; }
	h2 { margin: 0; font-size: 16px; }
</style>
