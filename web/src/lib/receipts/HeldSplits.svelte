<script lang="ts">
	// The splits made on this device before the full reading came. One whose items are the same goes over to its
	// bill by itself; the others wait here for a look.
	import { untrack } from 'svelte';
	import { SvelteSet } from 'svelte/reactivity';
	import { store } from '#lib/store.svelte.ts';
	import { splits } from '#lib/read/splits.svelte.ts';
	import { carry, extrasOf, picksOf } from '#lib/read/carry.ts';
	import { billLines } from '#lib/split/state.ts';
	import { rupees } from '#lib/format.ts';
	import Ask from '#lib/ui/Ask.svelte';
	import Button from '#lib/ui/Button.svelte';
	import Icon from '#lib/ui/Icon.svelte';

	let { list = false }: { /** Show the ones that wait; else only do the work. */ list?: boolean } = $props();
	/* eslint-disable @typescript-eslint/no-explicit-any */
	const read = $derived(new Map<string, any>(store.receipts.filter((r: any) => splits.at[r.id] && !r.scanning && (r.items?.length || solo(r))).map((r: any) => [r.id, r])));
	/** A UPI screen: one amount, split as a whole. */
	const solo = (r: any) => !r.items?.length && r.kind === 'upi' && Number(r.total) > 0;
	/** Shared out on the bill, or on its payment. */
	const hasSplit = (r: any) => Object.keys(r.assign ?? {}).length > 0 || !!store.transactions.find((t: any) => t.id === r.transactionId)?.split;
	const tried = new SvelteSet<string>();
	$effect(() => {
		if (list || store.offline) return;
		for (const [id, r] of read) untrack(() => void over(id, r));
	});
	async function over(id: string, r: any) {
		if (tried.has(id)) return;
		tried.add(id);
		// Shared out on the bill meanwhile: that one counts, and the user decides about this one.
		if (hasSplit(r)) return void store.toast(`${r.merchant || 'Your bill'} has a split already. Look at the one from this device once.`, '', undefined, 'held-' + id);
		const h = splits.at[id];
		if (solo(r)) {
			if (!h.draft.people.length || !(await store.assignReceipt(id, [], { ...(h.draft.whole ?? { mode: 'equal', values: {} }), people: h.draft.people }))) return;
			await splits.drop(id);
			return void store.toast(`Your split of ${r.merchant || 'the payment'} is on it now.`, 'credit');
		}
		const c = carry(h, billLines(r, r.total), Number(r.total) || 0);
		if (!c.sure) return void store.toast(`The full reading of ${r.merchant || 'your bill'} is a little different. Look at your split once.`, '', undefined, 'held-' + id);
		if (!(await store.assignReceipt(id, picksOf(c.draft, r), null, extrasOf(c.draft)))) return;
		await splits.drop(id);
		store.toast(`Your split of ${r.merchant || 'the bill'} is on the bill now.`, 'credit');
	}
	/** The bill was removed, or it was a second photo of another one. */
	const gone = (id: string) => !!store.snap && !store.offline && !store.receipts.some((r: any) => r.id === id);
	const waits = $derived(Object.entries(splits.at).filter(([id]) => !store.outbox.some((x) => x.id === id)));
</script>

{#if list && waits.length}
	<section aria-label="Your splits that wait">
		{#each waits as [id, h] (id)}
			<div class="row"><span><b>{h.shop || 'Bill'}</b><small>{rupees(h.total)} · {h.draft.people.length + 1} people · {read.has(id) ? 'look at it once' : gone(id) ? 'its bill is gone' : 'waits for the full reading'}</small></span>
				<span class="acts"><Ask text="This split is lost." onyes={() => void splits.drop(id)}><Button kind="quiet" label="Remove the split of {h.shop || 'this bill'}">Remove</Button></Ask>
				<Button kind={read.has(id) ? 'tonal' : undefined} href="/split/photo/{id}"><Icon name="users" size={16} /> Split</Button></span></div>
		{/each}
	</section>
{/if}

<style>
	section { padding: 4px 14px; border-radius: var(--radius-card); background: var(--surface); }
	.row { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 10px 0; }
	.row + .row { border-top: 1px solid var(--hairline); }
	span { min-width: 0; display: grid; gap: 2px; }
	.acts { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 6px; }
	b { font-size: 15px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	small { color: var(--dim-2); font-size: 13px; }
</style>
