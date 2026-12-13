<script lang="ts">
	// A payment Cashew already has (a recurring series it marks paid) on a day after the bank's last
	// fetch: the real row is not loaded yet. Dim, read only, and never counted in a total.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { M } from '#lib/store.svelte.ts';
	let { p }: { p: any } = $props();
	const since = $derived(p.fetchedUntil ? M.formatShortDate(p.fetchedUntil) : 'a while');
	const tip = $derived(`Cashew has this payment on ${M.formatShortDate(p.date)}. ${p.account} was last refreshed on ${since}, so the bank row is not loaded yet. Fetch ${p.account} to load it.`);
</script>

<div class="pend" title={tip} role="note" aria-label="Not in the bank data yet: {p.title}">
	<span class="ic" aria-hidden="true">⟳</span>
	<span class="l">
		<span class="nm">{p.title}</span>
		<span class="meta">{p.account} not refreshed since {since} · in Cashew</span>
	</span>
	<span class="a">−₹{M.formatGrouped(Math.abs(Math.round(p.amount)))}</span>
</div>

<style>
	.pend { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: 12px; min-height: 52px; padding: 6px var(--row-px, 12px); margin: 2px 0; border: 1px dashed var(--border-normal); border-radius: var(--r-lg); color: var(--dim-1); cursor: help; }
	.ic { display: grid; place-items: center; width: 32px; height: 32px; border-radius: 50%; background: color-mix(in srgb, var(--pending) 14%, transparent); color: var(--pending); font-size: 15px; font-weight: 700; }
	.l { display: grid; min-width: 0; }
	.nm { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; }
	.meta { color: var(--pending); font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.a { font-family: var(--mono); font-weight: 700; color: var(--dim-2); font-variant-numeric: tabular-nums; }
</style>
