<script lang="ts">
	import Button from '#lib/ui/Button.svelte';
	// One online order: when it comes, and from that day "Received it?". Used on
	// the bill, on the payment's panel and on Home (there the line names the order).
	import { store, M } from '#lib/store.svelte.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import Menu, { type MenuItem } from '#lib/ui/Menu.svelte';
	import { targetOf, type Answer, type Delivery } from './delivery.ts';

	let { d, named = false, onopen }: { d: Delivery; named?: boolean; onopen?: () => void } = $props();
	const to = $derived(targetOf(d));
	const say = (a: Answer, due?: string) => void store.setDelivery(to, a, due);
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

<div class="dl" class:ask={d.ask} class:named>
	{#if dating}
		<form onsubmit={(e) => { e.preventDefault(); if (day) say('date', day); dating = false; }}>
			<label>Arrives by <!-- svelte-ignore a11y_autofocus --><input type="date" bind:value={day} required autofocus onkeydown={(e) => { if (e.key === 'Escape') { e.stopPropagation(); dating = false; } }} /></label>
			<span class="acts"><Button kind="tonal" type="submit">Save</Button><Button onclick={() => (dating = false)}>Cancel</Button></span>
		</form>
	{:else}
		<Icon name={d.state === 'received' ? 'check' : 'truck'} size={18} />
		{#if named}
			<button type="button" class="what" onclick={() => onopen?.()}><b>{d.name}</b><span>{d.amount != null ? `₹${M.formatGrouped(d.amount)} · ` : ''}bought {M.formatDate(d.boughtOn)}</span></button>
		{:else}<span class="say">{text}</span>{/if}
		<span class="acts">
			{#if d.ask}
				<Button kind="tonal" label={named ? `Yes, ${d.name} came` : undefined} onclick={() => say('received')}><Icon name="check" size={15} /> Yes</Button>
				<Button label={named ? `Not yet, ${d.name}` : undefined} onclick={() => say('not_yet')}>Not yet</Button>
			{/if}
			<Menu {items} label={named ? `More for ${d.name}` : 'More about the delivery'} />
		</span>
	{/if}
</div>

<style>
	.dl { container-type: inline-size; min-width: 0; }
	.dl { display: flex; align-items: center; gap: 10px; min-height: 44px; padding: 2px 4px 2px 13px; border-radius: var(--r-md); background: var(--surface); color: var(--dim-1); font-size: 14px; font-weight: 600; }
	.dl.ask:not(.named) { background: color-mix(in srgb, var(--pending) 13%, var(--surface)); }
	.dl.ask > :global(svg) { color: var(--pending); }
	/* No room for the name beside the buttons (phone): they go on the next line. */
	.dl.named { flex-wrap: wrap; row-gap: 2px; padding-left: 4px; background: none; }
	.named .acts { margin-left: auto; }
	.say { flex: 1; min-width: 0; }
	.ask .say { color: var(--fg); }
	.what { flex: 1 1 170px; min-width: 0; min-height: 44px; display: grid; align-content: center; padding: 0 6px; border-radius: var(--r-sm); text-align: left; }
	@media (hover: hover) { .what:hover { background: var(--fill-hover); } }
	.what b, .what span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.what b { font-size: 14px; font-weight: 650; color: var(--fg); }
	.what span { font-size: 13px; font-weight: 500; color: var(--dim-2); }
	.acts { flex: none; display: flex; align-items: center; gap: 6px; }
	form { flex: 1; display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 6px 12px; padding: 4px 4px 4px 0; }
	label { display: inline-flex; align-items: center; gap: 8px; }
	input { min-height: 36px; padding: 0 10px; border: 0; border-radius: var(--r-sm); background: var(--raised); color: var(--fg); font: inherit; }
	@media (pointer: coarse) { input { min-height: 44px; } }
	@container (max-width: 340px) { }
</style>
