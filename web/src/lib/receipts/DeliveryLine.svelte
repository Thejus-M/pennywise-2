<script lang="ts">
	import DayInput from '#lib/ui/DayInput.svelte';
	import Button from '#lib/ui/Button.svelte';
	// One online order: when it comes, and from that day "Received it?". Used on
	// the bill, on the payment's panel and on Home (there the line names the order).
	import { store, M } from '#lib/store.svelte.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import Menu, { type MenuItem } from '#lib/ui/Menu.svelte';
	import { targetOf, type Answer, type Delivery } from './delivery.ts';

	let { d, named = false, compact = false, onopen }: { d: Delivery; named?: boolean; /** One line in a list of orders on Home. */ compact?: boolean; onopen?: () => void } = $props();
	const to = $derived(targetOf(d));
	const say = (a: Answer, due?: string) => {
		void store.setDelivery(to, a, due);
		// A tap by mistake: it can be taken back at once (later: the menu, "Wait for it again").
		if (a === 'received') store.toast(`${d.name || 'The order'} is received.`, '', undefined, 'delivery', () => void store.setDelivery(to, 'wait'));
	};
	let dating = $state(false);
	let day = $state('');
	function changeDate() {
		day = d.dueOn;
		dating = true;
	}
	const items = $derived<MenuItem[]>([
		...(d.state === 'waiting' && !d.ask ? [{ icon: 'check' as const, label: 'Received it', run: () => say('received') }] : []),
		...(d.state !== 'waiting' ? [{ icon: 'truck' as const, label: 'Wait for it again', run: () => say('wait') }] : []),
		{ icon: 'calendar' as const, label: 'Change date', run: changeDate },
		...(d.state === 'waiting' ? [{ icon: 'ban' as const, label: 'Not an order', run: () => say('not_online') }] : [])
	]);
	const text = $derived(d.state === 'received' ? 'Received' : d.ask ? 'Received it?' : `Arrives by ${M.formatDate(d.dueOn)}`);
</script>

<div class="host">
<div class="dl" class:ask={d.ask} class:named={named && !compact} class:compact>
	{#if dating}
		<form onsubmit={(e) => { e.preventDefault(); if (day) say('date', day); dating = false; }}>
			<div class="f">Arrives by <DayInput label="Arrives by" bind:value={day} ahead required autofocus onkeydown={(e) => { if (e.key === 'Escape') { e.stopPropagation(); dating = false; } }} /></div>
			<span class="acts"><Button kind="tonal" type="submit">Save</Button><Button onclick={() => (dating = false)}>Cancel</Button></span>
		</form>
	{:else}
		{#if compact}
			<button type="button" class="what" onclick={() => onopen?.()}><b>{d.name}</b><span>{d.amount != null ? `₹${M.formatGrouped(d.amount)} · ` : ''}<em class:due={d.ask}>{d.ask ? 'Received it?' : `by ${M.formatDate(d.dueOn)}`}</em></span></button>
			{#if d.ask}<Button small kind="tonal" label="Yes, {d.name} came" onclick={() => say('received')}><Icon name="check" size={15} /> Yes</Button>{/if}
			<Menu {items} label="More for {d.name}" />
		{:else}
		{#if named}<span class="ic" class:calm={!d.ask}><Icon name="truck" size={20} /></span>{:else}<Icon name={d.state === 'received' ? 'check' : 'truck'} size={18} />{/if}
		{#if named}
			<button type="button" class="what" onclick={() => onopen?.()}><small>{d.ask ? 'Received it?' : `Arrives by ${M.formatDate(d.dueOn)}`}</small><b>{d.name}</b><span>{d.amount != null ? `₹${M.formatGrouped(d.amount)} · ` : ''}bought {M.formatDate(d.boughtOn)}</span></button>
		{:else}<span class="say">{text}</span>{/if}
		<span class="acts">
			{#if d.ask}
				<Button kind="tonal" label={named ? `Yes, ${d.name} came` : undefined} onclick={() => say('received')}><Icon name="check" size={15} /> Yes</Button>
				<Button label={named ? `Not yet, ${d.name}` : undefined} onclick={() => say('not_yet')}>Not yet</Button>
			{/if}
			{#if !named}<Menu {items} label="More about the delivery" />{/if}
		</span>
		{#if named}<span class="dots"><Menu {items} label="More for {d.name}" /></span>{/if}
		{/if}
	{/if}
</div>
</div>

<style>
	.dl { min-width: 0; }
	.dl { display: flex; align-items: center; gap: 10px; min-height: 44px; padding: 2px 4px 2px 13px; border-radius: var(--r-md); background: var(--surface); color: var(--dim-1); font-size: 14px; font-weight: 600; }
	.dl.ask:not(.named) { background: color-mix(in srgb, var(--pending) 13%, var(--surface)); }
	.dl.ask > :global(svg) { color: var(--pending); }
	/* On Home: the question and the order, the menu at the end, and two buttons of one width below.
	   With room they stand beside the order. */
	.host { container-type: inline-size; }
	.dl.named { display: grid; grid-template-columns: 44px minmax(0, 1fr) auto; gap: 10px 12px; padding: 8px; background: none; }
	.ic { display: grid; place-items: center; width: 44px; height: 44px; border-radius: 50%; background: color-mix(in srgb, var(--pending) 14%, transparent); color: var(--pending); }
	.named .what { padding: 0; }
	.ic.calm { background: var(--raised); color: var(--dim-1); }
	.dl:not(.ask) .what small { color: var(--dim-2); }
	.what small { color: var(--pending); font-size: 12.5px; font-weight: 600; line-height: 17px; }
	.named .dots { grid-column: 3; grid-row: 1; }
	.named .acts { grid-column: 1 / -1; grid-row: 2; display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
	.named form { grid-column: 1 / -1; }
	@container (min-width: 560px) {
		.dl.named { grid-template-columns: 44px minmax(0, 1fr) auto auto; }
		.named .acts { grid-column: 3; grid-row: 1; }
		.named .dots { grid-column: 4; }
	}
	.dl.compact { background: none; padding: 2px 2px 2px 8px; gap: 8px; }
	.compact .what { padding: 4px 0; }
	.compact .what b { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.compact .what span { color: var(--dim-2); font-weight: 500; font-size: 13px; }
	.compact em { font-style: normal; }
	.compact em.due { color: var(--pending); font-weight: 600; }
	.say { flex: 1; min-width: 0; }
	.ask .say { color: var(--fg); }
	.what { flex: 1 1 170px; min-width: 0; min-height: 44px; display: grid; align-content: center; padding: 0 6px; border-radius: var(--r-sm); text-align: left; }
	@media (hover: hover) { .what:hover { background: var(--fill-hover); } }
	.what b, .what span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.what b { font-size: 16px; line-height: 22px; font-weight: 650; color: var(--fg); }
	.what span { font-size: 13px; font-weight: 500; color: var(--dim-2); }
	.acts { flex: none; display: flex; align-items: center; gap: 6px; }
	form { flex: 1; display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 6px 12px; padding: 4px 4px 4px 0; }
	.f { display: inline-flex; align-items: center; gap: 8px; }
	.f :global(.day > input) { min-height: 36px; padding: 0 10px; border: 0; border-radius: var(--r-sm); background: var(--raised); color: var(--fg); font: inherit; }
	@media (pointer: coarse) { .f :global(.day > input) { min-height: 44px; } }
</style>
