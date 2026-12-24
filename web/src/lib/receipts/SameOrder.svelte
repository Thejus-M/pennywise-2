<script lang="ts">
	import Button from '#lib/ui/Button.svelte';
	// Two photos that look like one order: join them, or say they are not. One
	// question at a time; an answer brings the next.
	import { store, M } from '#lib/store.svelte.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import { collapse } from '#lib/motion.ts';

	let { onopen }: { onopen: (id: string) => void } = $props();
	const byId = $derived(new Map<string, any>(store.receipts.map((r: any) => [r.id, r])));
	const pairs = $derived(store.sameOrder.filter((p) => byId.has(p.id) && byId.has(p.page_id)));
	const p = $derived(pairs[0] ?? null);
	const main = $derived(p ? byId.get(p.id) : null);
	const page = $derived(p ? byId.get(p.page_id) : null);
	const shop = $derived(main?.merchant || page?.merchant || 'Two bills');
	const adds = $derived(
		!p ? '' : p.checking ? 'Checking what the second photo adds…'
		: p.what === 'more' ? `The second photo adds ${p.items} item${p.items === 1 ? '' : 's'}.`
		: p.what === 'info' ? 'The second photo adds details, no new items.'
		: p.what === 'picture' ? 'The second photo is only a picture.'
		: p.what === 'same' ? 'The second photo shows the same items again.' : ''
	);
	const rs = (n: any) => (n == null ? 'no total' : '₹' + M.formatGrouped(Math.abs(Number(n))));
</script>

{#if p && main && page}
	<section class="same" aria-label="Same order?" transition:collapse>
		<div class="pics">
			{#each [main, page] as r (r.id)}
				<button type="button" onclick={() => onopen(r.id)} aria-label="Open the bill from {r.merchant || 'an unnamed shop'}, {rs(r.total)}">
					{#if r.storedPath}<img src={store.photoUrl(r.id)} alt="" loading="lazy" />{:else}<Icon name="receipt" size={18} />{/if}
				</button>
			{/each}
		</div>
		<div class="say">
			<b>Same order?</b>
			<span>{shop} · {rs(main.total)} and {rs(page.total)}, {p.same_id ? 'same order number' : main.date === page.date && p.what !== 'picture' ? 'same day' : 'added together'}{pairs.length > 1 ? ` · ${pairs.length - 1} more to check` : ''}</span>
			{#if adds}<span aria-live="polite">{adds}</span>{/if}
		</div>
		<div class="acts">
			<Button kind="tonal" onclick={() => void store.joinBills(p.id, p.page_id)}><Icon name="join" size={16} /> Join</Button>
			<Button onclick={() => void store.notSameOrder(p.id, p.page_id)}>Not the same</Button>
		</div>
	</section>
{/if}

<style>
	.same { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 14px; padding: 8px 10px 8px 12px; border-radius: var(--r-lg); background: var(--surface); }
	.pics { display: flex; gap: 4px; }
	.pics button { width: 44px; height: 48px; display: grid; place-items: center; overflow: hidden; border-radius: var(--r-sm); background: var(--sunken); color: var(--dim-2); }
	.pics img { width: 100%; height: 100%; object-fit: cover; object-position: top; display: block; }
	.say { flex: 1 1 200px; min-width: 0; display: grid; gap: 1px; }
	.say b { font-size: 14px; font-weight: 650; }
	.say span { font-size: 13px; color: var(--dim-2); }
	.acts { display: flex; gap: 8px; }
	@media (max-width: 599px) { .say { flex-basis: calc(100% - 110px); } .acts { width: 100%; } }
	@media (max-width: 599px) { .acts :global(.b) { flex: 1; } }
</style>
