<script lang="ts">
	// Who has which part of a payment, who paid it back, and "Mark paid". With a bill or without one.
	import Button from '#lib/ui/Button.svelte';
	import { store, M } from '#lib/store.svelte.ts';
	import { shareModel } from '#lib/split/share.ts';
	import ShareSheet from '#lib/split/ShareSheet.svelte';
	import { personInitials, splitColor } from '#lib/split/maths.ts';

	let { t, receipt = null }: { t: any; receipt?: any } = $props();
	const MOST = 5;
	const split = $derived(t.split);
	const order = $derived<string[]>(['You', ...split.people.map((p: any) => p.person)]);
	const owing = $derived(split.people.filter((p: any) => !p.settled));
	const paid = $derived(split.people.filter((p: any) => p.settled));
	let all = $state(false);
	const shown = $derived(all || split.people.length <= MOST ? [...owing, ...paid] : owing);
	const rs = (n: number) => '₹' + M.formatGrouped(Number(n) || 0);
	let sharing = $state(false);
	const sm = $derived(shareModel(M.transactionDisplayName(t, store.merchantNames), M.formatFullDate(t.date), split, receipt));
</script>

<section class="split">
	<div class="top">
		<h3>Split · {split.people.length + 1} people</h3>
		<span class="acts"><Button small kind="quiet" onclick={() => (sharing = true)}>Share</Button><Button small kind="quiet" href="/split/{t.id}">Edit</Button></span>
	</div>
	<p class="sum">{split.owed > 0.005 ? `Your part ${rs(split.myShare)} of ${rs(split.paid)}` : `Everyone paid you back. Your part ${rs(split.myShare)}`}</p>
	<ul>
		{#each shown as p (p.person)}
			<li class:done={p.settled}>
				<span class="dot" style="--c: {splitColor(p.person, order)}" aria-hidden="true">{personInitials(p.person)}</span>
				<span class="who">{p.person}<small>{p.settled ? 'paid you back' : 'owes you'}</small></span>
				<span class="num">{rs(p.share)}</span>
				{#if p.settled}<Button small kind="quiet" disabled={store.offline} label="{p.person} did not pay yet" onclick={() => store.markPaid(t, p.person, false)}>Not paid</Button>
				{:else}<Button small disabled={store.offline} label="Mark {p.person} as paid" onclick={() => store.markPaid(t, p.person, true)}>Mark paid</Button>{/if}
			</li>
		{/each}
	</ul>
	{#if !all && split.people.length > MOST && paid.length}<Button small kind="quiet" onclick={() => (all = true)}>{paid.length} paid</Button>{/if}
</section>
{#if sharing}<ShareSheet m={sm} person="" onclose={() => (sharing = false)} />{/if}

<style>
	.split { padding-top: 8px; border-top: 1px solid var(--sep); }
	.top { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
	h3 { margin: 0; font-size: 13px; font-weight: 700; color: var(--dim-1); }
	.acts { display: flex; gap: 2px; margin-right: -8px; }
	.sum { margin: 0; color: var(--dim-1); font-size: 13px; }
	ul { list-style: none; margin: 4px 0 0; padding: 0; }
	li { display: grid; grid-template-columns: auto minmax(0, 1fr) auto auto; align-items: center; gap: 10px; min-height: 44px; }
	.dot { display: grid; place-items: center; width: 28px; height: 28px; border-radius: 50%; background: color-mix(in srgb, var(--c) 24%, transparent); color: color-mix(in srgb, var(--c) 65%, var(--fg)); font-size: 11px; font-weight: 700; }
	.who { min-width: 0; overflow: hidden; text-overflow: ellipsis; font-size: 14px; font-weight: 600; }
	small { display: block; color: var(--pending); font-size: 12px; font-weight: 500; }
	.done small { color: var(--credit); }
	.num { font-size: 14px; }
</style>
