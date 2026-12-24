<script lang="ts">
	// A calendar feed of card due dates. The link holds a secret, so it is behind the Copy button.
	import Button from '#lib/ui/Button.svelte';
	import Skeleton from '#lib/ui/Skeleton.svelte';
	import Ask from '#lib/ui/Ask.svelte';
	import Switch from '#lib/ui/Switch.svelte';
	import { api } from '#lib/api.ts';
	import { store } from '#lib/store.svelte.ts';
	import { settings } from './state.svelte.ts';

	const cal = $derived(settings.cal);
	const url = $derived(cal?.token ? `${location.origin}/api/v1/calendar.ics?token=${cal.token}` : '');
	const onlyHere = /^(localhost|127\.|\[::1\])/.test(location.hostname);
	async function set(body: Record<string, boolean>) {
		try {
			settings.cal = await api.post('/calendar', body);
		} catch (e) {
			store.toast((e as Error).message, 'debit');
		}
	}
	let shown = $state(false); // when the browser does not let us copy
	async function copy() {
		try {
			await navigator.clipboard.writeText(url);
			store.toast('Link copied. Now add it in your calendar.', 'credit');
		} catch {
			shown = true;
		}
	}
</script>

<section class="card">
	{#if !cal && !settings.failed.cal}
		<Skeleton rows={2} />
	{:else if !cal}
		<p class="help">The calendar did not load.</p>
		<span><Button onclick={() => settings.load()}>Try again</Button></span>
	{:else}
		<Switch label="Card due dates in your calendar" hint="Each bill shows on its due day, with a reminder the day before." checked={cal.enabled} onchange={(v) => set({ enabled: v })} />
		{#if cal.enabled}
			<Switch label="Show amounts in the calendar" checked={cal.amounts} onchange={(v) => set({ amounts: v })} />
			{#if onlyHere}<p class="help">This link works only on this PC. Open Settings on your phone to get a link for the phone.</p>{/if}
			<span class="buttons">
				<Button kind="main" onclick={copy}>Copy the link</Button>
				<Button href={url.replace(/^https?:/, 'webcal:')}>Open in the calendar app</Button>
				<Ask text="Make a new link? Calendars with the old link stop getting dates." yes="Make a new link" onyes={() => set({ rotate: true })}>{#snippet children(ask)}<Button kind="quiet" onclick={ask}>New link</Button>{/snippet}</Ask>
			</span>
			{#if shown}<input readonly value={url} onfocus={(e) => e.currentTarget.select()} aria-label="Calendar link" />{/if}
			<h3>Add it</h3>
			<ul>
				<li><b>iPhone.</b> Settings, Calendar, Accounts, Add Account, Other, Add Subscribed Calendar. Paste the link.</li>
				<li><b>Google Calendar.</b> It can only read links that are open to the internet, so this one does not work there.</li>
				<li><b>Android and computers.</b> Any calendar app that can subscribe to a link, such as ICSx⁵ or Thunderbird.</li>
			</ul>
			<p class="help">Your device must reach this PC (same Wi-Fi, or Tailscale) to get new dates, and Pennywise must be unlocked. Anyone with the link can see the dates.</p>
		{/if}
	{/if}
</section>
