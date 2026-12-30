<script lang="ts">
	// Who has which part of a payment, who paid it back, and "Mark paid". With a bill or without one.
	import { goto } from '$app/navigation';
	import Menu from '#lib/ui/Menu.svelte';
	import Button from '#lib/ui/Button.svelte';
	import { store, M } from '#lib/store.svelte.ts';
	import { shareModel } from '#lib/split/share.ts';
	import ShareSheet from '#lib/split/ShareSheet.svelte';
	import { personInitials, splitColor } from '#lib/split/maths.ts';

	let { t, receipt = null }: { t: any; receipt?: any } = $props();
	const split = $derived(t.split);
	const order = $derived<string[]>(['You', ...split.people.map((p: any) => p.person)]);
	/** Everybody: you first, then who still owes, then who paid. */
	const people = $derived([...split.people].sort((a: any, b: any) => Number(!!a.settled) - Number(!!b.settled)));
	/** The person whose button is open. */
	let who = $state('');
	const rs = (n: number) => '₹' + M.formatGrouped(Number(n) || 0);
	let sharing = $state(false);
	const sm = $derived(shareModel(M.transactionDisplayName(t, store.merchantNames), M.formatFullDate(t.date), split, receipt));
</script>

<section class="split">
	<div class="top">
		<h3>Split · {split.people.length + 1} people<span class="sum">{split.owed > 0.005 ? `you get ${rs(split.owed)}` : 'all paid'}</span></h3>
		<Menu label="More about the split" items={[{ icon: 'pencil', label: 'Change the split', run: () => void goto(`/split/${t.id}`) }, { icon: 'copy', label: 'Share it', run: () => (sharing = true) }]} />
	</div>
	<!-- One row of faces: a tap shows that person's part, and "Mark as paid". -->
	<div class="faces" role="group" aria-label="People in the split">
		<button type="button" class="face" aria-pressed={who === 'You'} onclick={() => (who = who === 'You' ? '' : 'You')}><span class="dot" style="--c: {splitColor('You', order)}">Y</span></button>
		{#each people as p (p.person)}
			<button type="button" class="face" class:done={p.settled} aria-pressed={who === p.person} aria-label="{p.person}, {rs(p.share)}, {p.settled ? 'paid you back' : 'owes you'}" onclick={() => (who = who === p.person ? '' : p.person)}>
				<span class="dot" style="--c: {splitColor(p.person, order)}">{personInitials(p.person)}</span>
				{#if p.settled}<i class="tick" aria-hidden="true"></i>{/if}
			</button>
		{/each}
	</div>
	{#if who === 'You'}
		<div class="one"><span class="who">You<small class="own">your part</small></span><span class="num">{rs(split.myShare)}</span></div>
	{:else}
		{@const p = people.find((x: any) => x.person === who)}
		{#if p}
			<div class="one" class:done={p.settled}>
				<span class="who">{p.person}<small>{p.settled ? 'paid you back' : 'owes you'}</small></span>
				<span class="num">{rs(p.share)}</span>
				{#if p.settled}<Button small disabled={store.offline} label="{p.person} did not pay yet" onclick={() => store.markPaid(t, p.person, false)}>Not paid yet</Button>
				{:else}<Button small kind="tonal" disabled={store.offline} label="Mark {p.person} as paid" onclick={() => store.markPaid(t, p.person, true)}>Mark as paid</Button>{/if}
			</div>
		{/if}
	{/if}
</section>
{#if sharing}<ShareSheet m={sm} person="" onclose={() => (sharing = false)} />{/if}

<style>
	.split { padding-top: 8px; border-top: 1px solid var(--sep); }
	.top { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
	h3 { margin: 0; font-size: 13px; font-weight: 700; color: var(--dim-1); }
	.sum { margin-left: 8px; color: var(--dim-2); font-weight: 600; }
	.faces { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 6px; }
	.face { position: relative; border-radius: 50%; padding: 2px; }
	.face[aria-pressed='true'] { box-shadow: 0 0 0 2px var(--accent); }
	.face.done .dot { opacity: 0.55; }
	.tick { position: absolute; right: -1px; bottom: -1px; width: 10px; height: 10px; border-radius: 50%; background: var(--credit); border: 2px solid var(--surface); }
	.one { display: grid; grid-template-columns: minmax(0, 1fr) auto auto; align-items: center; gap: 10px; margin-top: 8px; padding: 8px 10px; border-radius: var(--r-md); background: var(--raised); }
	small.own { color: var(--dim-2); }
	.dot { display: grid; place-items: center; width: 36px; height: 36px; border-radius: 50%; background: color-mix(in srgb, var(--c) 24%, transparent); color: color-mix(in srgb, var(--c) 65%, var(--fg)); font-size: 11px; font-weight: 700; }
	.who { min-width: 0; overflow: hidden; text-overflow: ellipsis; font-size: 14px; font-weight: 600; }
	small:not(.own) { color: var(--pending); }
	small { display: block; font-size: 12px; font-weight: 500; }
	.done small:not(.own) { color: var(--credit); }
	.num { font-size: 14px; }
</style>
