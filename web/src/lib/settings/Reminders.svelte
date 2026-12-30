<script lang="ts">
	// Card reminders on this phone: a push from the server, also when the app is closed.
	// The texts name no bank, card or amount.
	import Button from '#lib/ui/Button.svelte';
	import Switch from '#lib/ui/Switch.svelte';
	import { p2 } from '#lib/p2/client.ts';
	import { store } from '#lib/store.svelte.ts';
	import { report } from '#lib/fault.ts';

	const can = typeof window !== 'undefined' && 'serviceWorker' in navigator && 'PushManager' in window && 'Notification' in window;
	let on = $state(false);
	let busy = $state(false);
	let step = $state('');
	let fault = $state('');
	/** A step of the browser that may never answer: stop it with a clear reason. */
	function limit<T>(p: Promise<T>, secs: number, why: string): Promise<T> {
		return Promise.race([p, new Promise<T>((_, no) => setTimeout(() => no(new Error(why)), secs * 1000))]);
	}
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
		fault = '';
		// Ask first, while the tap still counts: some browsers (Samsung Internet) refuse a later ask.
		const asked = want && Notification.permission !== 'granted' ? Notification.requestPermission() : Promise.resolve(Notification.permission);
		try {
			step = 'Starting the app helper…';
			const reg = (await navigator.serviceWorker.getRegistration()) ?? (await limit(navigator.serviceWorker.ready, 10, 'The app helper is not running. Reload the page and try again.'));
			let sub = await reg.pushManager.getSubscription();
			if (want) {
				step = 'Asking the browser for permission…';
				const perm = await limit(asked, 60, 'The browser did not ask for permission. Allow notifications in its site settings.');
				if (perm !== 'granted') throw new Error('Notifications are blocked for this site. In Samsung Internet: Settings, Sites and downloads, Notifications: allow this site. Also allow notifications for the browser in the phone settings.');
				step = 'Getting the server key…';
				const { key: k } = await p2<{ key: string }>('/push/key', { timeout: 30000 });
				step = 'Joining the browser push service…';
				sub ??= await limit(reg.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: key(k) }), 20, 'The browser push service did not answer. Some browsers (for example Brave, or a phone with no Google services) block it: turn on Google push in the browser settings, or use Chrome.');
				step = 'Saving…';
				await p2('/push/subscribe', { body: { sub: sub.toJSON(), on: true } });
				store.toast('Reminders come to this device now.', 'credit');
			} else if (sub) {
				await p2('/push/subscribe', { body: { sub: sub.toJSON(), on: false } });
				await sub.unsubscribe();
			}
			on = want;
		} catch (e) {
			fault = (e as Error).message;
		} finally {
			busy = false;
			step = '';
		}
	}
	/** Shows one pop-up from this page, with no server and no push service: can this phone show them at all? */
	/** What happened, for the server's log too: a phone has no console. */
	function told(what: string) {
		fault = what;
		report(`popup: ${what}`);
	}
	async function here() {
		fault = '';
		const perm = typeof Notification === 'undefined' ? 'none' : Notification.permission;
		if (perm !== 'granted') return told(`This browser says pop-ups are ${perm === 'denied' ? 'blocked' : 'not allowed yet'} for this site. Allow them in the browser's site settings.`);
		try {
			const reg = (await navigator.serviceWorker.getRegistration()) ?? (await limit(navigator.serviceWorker.ready, 5, 'no worker'));
			if (!reg.active) return told('The app part that shows pop-ups is not running. Close the app fully and open it again.');
			await limit(reg.showNotification('Pennywise', { body: 'A pop-up from this device. If you see it, pop-ups work here.', tag: 'pw-here' }), 5, 'the browser did not answer');
			const shown = (await reg.getNotifications({ tag: 'pw-here' }).catch(() => [])).length;
			report(`popup: shown, the browser lists ${shown ? 'it' : 'none'}`);
			store.toast(shown ? 'Shown. If you see no pop-up, the phone hides them for this app.' : 'The browser took it but does not show it. Check the browser’s own notification setting in the phone settings.', '');
		} catch (e) {
			told(`This device cannot show a pop-up: ${(e as Error).message}`);
		}
	}
	async function test() {
		await p2('/push/test', { body: { endpoint: (await (await navigator.serviceWorker.ready).pushManager.getSubscription())?.endpoint ?? null } }).catch((e) => store.toast((e as Error).message, 'debit'));
		store.toast('A test is on its way.', '');
	}
</script>

<section class="card" aria-labelledby="rem-h" id="reminders">
	<h2 id="rem-h">Card reminders</h2>
	<p class="sub">A bill due in 7 days, tomorrow, and on the day every 5 hours until it is paid. Also when a card, or all cards together, use more than 30% of the limit, and 7 days before such a bill is made. This computer shows them too.</p>
	{#if can}
		<Switch checked={on} disabled={busy || store.offline} label="On this device" onchange={(v: boolean) => set(v)} />
		{#if step}<p class="sub" role="status">{step}</p>{/if}
		{#if fault}<p class="bad" role="alert">{fault}</p>{/if}
		{#if on}<div class="tests"><Button small kind="quiet" onclick={test}>Send a test</Button><Button small kind="quiet" onclick={here}>Pop-up here</Button></div>{/if}
	{:else}
		<p class="sub">This browser cannot get reminders. On a phone, install the app first.</p>
	{/if}
</section>

<style>
	.sub { color: var(--dim-1); font-size: 13px; margin: 4px 0 8px; }
	.bad { color: var(--debit); font-size: 13px; margin: 6px 0; }
	.tests { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
	h2 { margin: 0; font-size: 16px; }
</style>
