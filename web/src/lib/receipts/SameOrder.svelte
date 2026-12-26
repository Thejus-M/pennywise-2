<script lang="ts">
	import Button from '#lib/ui/Button.svelte';
	// Two photos that look like one order: join them, or say they are not. One
	// question at a time; an answer brings the next.
	import { store, M } from '#lib/store.svelte.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import Segment from '#lib/ui/Segment.svelte';
	import Sheet from '#lib/ui/Sheet.svelte';
	import { day } from '#lib/format.ts';
	import { collapse } from '#lib/motion.ts';

	/** The compare view: both photos, or one of them over the whole width. */
	let big = $state<'' | 'both' | 'one' | 'two'>('');
	const facts = (r: any) => [r.merchant || 'No shop name', r.date ? day(r.date) : ''].filter(Boolean).join(' · ');
	/** An answer closes the view; the next question starts small. */
	function say(join: boolean) {
		if (!p) return;
		big = '';
		void (join ? store.joinBills(p.id, p.page_id) : store.notSameOrder(p.id, p.page_id));
	}
	function keep(r: any) {
		if (!main || !page) return;
		big = '';
		void store.keepOneBill(r.id, r.id === main.id ? page.id : main.id);
	}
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
		<div class="say">
			<b>Same order?</b>
			<span>{shop} · {rs(main.total)} and {rs(page.total)}, {p.same_id ? 'same order number' : main.date === page.date && p.what !== 'picture' ? 'same day' : 'added together'}{pairs.length > 1 ? ` · ${pairs.length - 1} more to check` : ''}</span>
			{#if adds}<span aria-live="polite">{adds}</span>{/if}
		</div>
		<div class="pics">
			{#each [main, page] as r, i (r.id)}
				<div class="pic"><button type="button" onclick={() => (big = store.wide ? 'both' : i ? 'two' : 'one')} aria-label="Make the photo big: {r.merchant || 'an unnamed shop'}, {rs(r.total)}">
					<span class="ph">{#if r.storedPath}<img src={store.smallPhotoUrl(r.id)} alt="" loading="lazy" />{:else}<Icon name="receipt" size={24} />{/if}<i><Icon name="expand" size={16} /></i></span>
					<b class="num">{rs(r.total)}</b><small>{facts(r)}</small>
				</button>
				<Button onclick={() => keep(r)}><Icon name="check" size={16} /> Keep only this</Button></div>
			{/each}
		</div>
		<div class="acts">
			<Button kind="tonal" onclick={() => say(true)}><Icon name="join" size={16} /> Join</Button>
			<Button onclick={() => say(false)}>Not the same</Button>
		</div>
	</section>
	{#if big}
		<Sheet title="Same order?" sub={adds} size={720} onclose={() => (big = '')}>
			<Segment label="Photo" full value={big} onpick={(v: string) => (big = v as typeof big)} options={[{ id: 'both', label: 'Both' }, { id: 'one', label: 'First' }, { id: 'two', label: 'Second' }]} />
			<div class="cmp" class:both={big === 'both'}>
				{#each big === 'both' ? [main, page] : [big === 'one' ? main : page] as r (r.id)}
					<figure>
						<figcaption><b class="num">{rs(r.total)}</b><small>{facts(r)}</small></figcaption>
						{#if r.storedPath}<img src={store.photoUrl(r.id)} alt="The bill from {r.merchant || 'an unnamed shop'}" />{:else}<p>No photo is kept.</p>{/if}
						<Button onclick={() => keep(r)}><Icon name="check" size={16} /> Keep only this</Button>
					</figure>
				{/each}
			</div>
			{#snippet foot()}<Button onclick={() => say(false)}>Not the same</Button><Button kind="main" onclick={() => say(true)}>Join</Button>{/snippet}
		</Sheet>
	{/if}
{/if}

<style>
	.same { display: grid; gap: 12px; padding: 14px; border-radius: var(--r-lg); background: var(--surface); }
	.say { min-width: 0; display: grid; gap: 2px; }
	.say b { font-size: 16px; font-weight: 700; }
	.say span { font-size: 13px; line-height: 1.4; color: var(--dim-2); }
	.pics { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 10px; max-width: 560px; }
	.pics button { min-width: 0; display: grid; gap: 2px; align-content: start; text-align: left; border-radius: var(--r-md); }
	.ph { position: relative; display: grid; place-items: center; width: 100%; height: clamp(220px, 62vw, 320px); margin-bottom: 4px; overflow: hidden; border-radius: var(--r-md); background: var(--sunken); color: var(--dim-2); }
	.ph img { width: 100%; height: 100%; object-fit: contain; display: block; }
	.ph i { position: absolute; right: 8px; bottom: 8px; display: grid; place-items: center; width: 32px; height: 32px; border-radius: 50%; background: rgb(0 0 0 / 0.65); color: #fff; }
	.pics b { font-size: 15px; }
	small { color: var(--dim-2); font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.pic { display: grid; gap: 8px; align-content: space-between; min-width: 0; }
	.acts { display: flex; gap: 8px; }
	@media (max-width: 599px) { .acts :global(.b) { flex: 1; } }
	.cmp { margin-top: 12px; display: grid; gap: 10px; }
	.cmp.both { grid-template-columns: repeat(2, minmax(0, 1fr)); align-items: start; }
	figure { min-width: 0; margin: 0; display: grid; grid-template-columns: minmax(0, 1fr); gap: 6px; }
	figcaption { display: grid; min-width: 0; }
	figure img { display: block; width: 100%; border-radius: var(--r-md); background: #fff; }
</style>
