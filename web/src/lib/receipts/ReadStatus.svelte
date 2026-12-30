<script lang="ts">
	// What happens to a photo that is being read: is it in line, does the model load, does it work, how many
	// tokens, how fast. `lines`: the bill as the model writes it, too.
	import BillSlip from './BillSlip.svelte';
	import FirstLook from './FirstLook.svelte';
	import { looks } from '#lib/read/looks.svelte.ts';
	import { store } from '#lib/store.svelte.ts';
	import { LiveBill } from './live-bill.svelte.ts';
	import { STEPS } from './read-status.ts';
	import { billFromReply, parsePartialJson } from './scan-stream.ts';

	let { id, lines = false, watch }: { id: string; lines?: boolean; /** Someone follows this photo already. */ watch?: LiveBill } = $props();
	// svelte-ignore state_referenced_locally
	const it = watch ?? new LiveBill(() => id);
	const live = $derived(it.live);
	const lost = $derived(it.lost);
	const w = $derived(it.words);
	/** What the model says now: its thinking first, then its answer. */
	const said = $derived(live?.text || live?.thought || '');
	let box = $state<HTMLElement>();
	let free = false; // the user scrolled up to read
	$effect(() => {
		void said;
		if (box && !free) box.scrollTop = box.scrollHeight;
	});
	/** Linked already: the bill shows its payment. */
	const txn = $derived(store.receipts.find((r: any) => r.id === id)?.transactionId ?? '');
	/** An item whose name is not written yet does not show. */
	const bill = $derived.by(() => {
		const o = lines && live?.text ? parsePartialJson(live.text) : null;
		if (!o || typeof o !== 'object') return null;
		const b = billFromReply(o, `live:${id}`);
		b.items = b.items.filter((i: any) => i.description);
		return b.merchant || b.items.length ? b : null;
	});
</script>

<div class="rs">
	{#if looks.at[id]}<FirstLook {id} look={looks.at[id]} linked={txn} onlink={txn ? undefined : (to) => void store.linkReceipt(id, to)} />{/if}
	<!-- Only the step is read aloud, not each second. -->
	<p class="head" role="status">{lost ? 'The server does not answer' : (w?.head ?? 'Reading the photo')}</p>
	{#if w}
		<ol aria-hidden="true">{#each STEPS as s, i (s)}<li class:done={i < w.at} class:now={i === w.at} class:part={i === w.at && w.seen !== undefined} style:--seen="{(w.seen ?? 0) * 100}%"><i></i>{s}</li>{/each}</ol>
		{#if w.why}<p class="why">{w.why}</p>{/if}
		<p class="facts num">{w.facts.join(' · ')}</p>
	{/if}
	{#if said}
		<pre bind:this={box} onscroll={() => { if (box) free = box.scrollHeight - box.scrollTop - box.clientHeight > 40; }} aria-label={live?.text ? 'The answer of the model' : 'What the model thinks'}>{said}<i class="cur" aria-hidden="true"></i></pre>
	{/if}
	{#if bill}
		<div class="slip"><BillSlip receipt={bill} /></div>
	{/if}
</div>

<style>
	.rs { display: grid; grid-template-columns: minmax(0, 1fr); gap: 8px; }
	p { margin: 0; }
	.head { font-size: 15px; font-weight: 700; }
	.why, .facts { color: var(--dim-2); font-size: 13px; line-height: 1.45; }
	.facts { color: var(--dim-1); overflow-wrap: anywhere; }
	ol { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 6px; }
	li { display: grid; gap: 5px; color: var(--dim-2); font-size: 12px; }
	li i { height: 4px; border-radius: 2px; background: var(--chip); }
	li.done i { background: var(--accent); }
	li.now { color: var(--fg); font-weight: 700; }
	li.now i { background: linear-gradient(90deg, var(--accent) 40%, var(--chip) 60%) 100% 0 / 250% 100%; animation: go 1.6s linear infinite; }
	li.now.part i { animation: none; background: linear-gradient(90deg, var(--accent) var(--seen), var(--chip) 0); }
	@keyframes go { to { background-position: 0 0; } }
	.slip { max-width: 420px; }
	pre { margin: 0; height: 132px; overflow: auto; overscroll-behavior: contain; scrollbar-width: thin; line-height: 1.5; padding: 10px; border-radius: var(--r-md); background: var(--chip); font-size: 12px; white-space: pre-wrap; overflow-wrap: anywhere; }
	.cur { display: inline-block; width: 7px; height: 13px; margin-left: 2px; vertical-align: -2px; background: var(--accent); animation: blink 1s steps(2) infinite; }
	@keyframes blink { 50% { opacity: 0; } }
	@media (prefers-reduced-motion: reduce) { .cur { animation: none; } li.now i { animation: none; background: color-mix(in srgb, var(--accent) 50%, var(--chip)); } }
</style>
