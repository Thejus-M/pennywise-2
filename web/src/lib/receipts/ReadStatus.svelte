<script lang="ts">
	// What happens to a photo that is being read: is it in line, does the model load, does it work, how many
	// tokens, how fast. `lines`: the bill as the model writes it, too.
	import { store } from '#lib/store.svelte.ts';
	import { billLive } from '#lib/p2/bridge.ts';
	import BillSlip from './BillSlip.svelte';
	import { billFromReply, parsePartialJson } from './scan-stream.ts';
	import { readWords, STEPS, type ReadLive } from './read-status.ts';

	let { id, lines = false }: { id: string; lines?: boolean } = $props();
	let live = $state.raw<ReadLive | null>(null);
	let got = $state(0);
	let now = $state(0);
	let lost = $state(false);
	let raw = $state(false);
	$effect(() => {
		const mine = id;
		let stop = false;
		let gone = 0;
		let timer: ReturnType<typeof setTimeout>;
		const ask = async () => {
			if (!document.hidden) {
				try {
					const l = await billLive(mine);
					if (stop) return;
					lost = false;
					// Done: the bill itself comes with the next data. One empty answer can be the moment between two steps.
					if (l) [live, got, gone] = [l as ReadLive, Date.now(), 0];
					else if (++gone === 2) void store.refresh(true);
				} catch {
					if (stop) return;
					lost = true;
				}
			}
			timer = setTimeout(ask, lost || gone > 2 ? 5000 : 1500);
		};
		void ask();
		const clock = setInterval(() => (now = Date.now()), 1000);
		return () => {
			stop = true;
			clearTimeout(timer);
			clearInterval(clock);
		};
	});
	/** The seconds go on between two answers of the server. */
	const w = $derived(live ? readWords({ ...live, seconds: (live.seconds ?? 0) + Math.max(0, Math.floor((now - got) / 1000)) }) : null);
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
	<!-- Only the step is read aloud, not each second. -->
	<p class="head" role="status">{lost ? 'The server does not answer' : (w?.head ?? 'Reading the photo')}</p>
	{#if w}
		<ol aria-hidden="true">{#each STEPS as s, i (s)}<li class:done={i < w.at} class:now={i === w.at}><i></i>{s}</li>{/each}</ol>
		{#if w.why}<p class="why">{w.why}</p>{/if}
		<p class="facts num">{w.facts.join(' · ')}</p>
	{/if}
	{#if bill}
		<div class="slip"><BillSlip receipt={bill} /></div>
	{/if}
	{#if lines && live?.text}
		<button type="button" class="raw" aria-expanded={raw} onclick={() => (raw = !raw)}>{raw ? 'Hide the text of the model' : 'Show the text of the model'}</button>
		{#if raw}<pre>{live.text}</pre>{/if}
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
	@keyframes go { to { background-position: 0 0; } }
	.slip { max-width: 420px; }
	.raw { justify-self: start; min-height: 40px; color: var(--accent-text); font-size: 13px; font-weight: 600; }
	pre { margin: 0; max-height: 240px; overflow: auto; padding: 10px; border-radius: var(--r-md); background: var(--chip); font-size: 12px; white-space: pre-wrap; overflow-wrap: anywhere; }
	@media (pointer: coarse) { .raw { min-height: 44px; } }
	@media (prefers-reduced-motion: reduce) { li.now i { animation: none; background: color-mix(in srgb, var(--accent) 50%, var(--chip)); } }
</style>
