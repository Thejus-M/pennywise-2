<script lang="ts">
	// They paid me back: which money was it? Nothing is guessed; the likely ones are only first.
	import { store, M } from '#lib/store.svelte.ts';
	import { day } from '#lib/format.ts';
	import { credits, sum, type Part, type Person } from './people.ts';
	import Button from '#lib/ui/Button.svelte';
	import Sheet from '#lib/ui/Sheet.svelte';

	let { p, parts, onclose }: { p: Person; parts: Part[]; onclose: () => void } = $props();
	const rs = (n: number) => '₹' + M.formatGrouped(Number(n) || 0);
	const nameOf = (t: any) => M.transactionDisplayName(t, store.merchantNames);
	let credit = $state('');
	let most = $state(8);
	let busy = $state(false);
	const list = $derived(credits(p, parts, store.transactions, nameOf, store.people));

	async function save() {
		busy = true;
		const ok = await store.settleParts(p.name, parts.map((x) => x.id), credit, sum(parts));
		busy = false;
		if (ok) onclose();
	}
</script>

<Sheet title="{p.name} paid {rs(sum(parts))}" sub={parts.length === 1 ? 'One part' : `${parts.length} parts together`} {onclose}>
	<ul>
		<li><label class:on={!credit}><input type="radio" name="credit" checked={!credit} onchange={() => (credit = '')} /><span class="nm">Cash, or not in the list</span></label></li>
		{#each list.slice(0, most) as t (t.id)}
			<li><label class:on={credit === t.id}><input type="radio" name="credit" checked={credit === t.id} onchange={() => (credit = t.id)} />
				<span class="nm">{nameOf(t)}<small>{day(t.date)}</small></span><span class="num">+{rs(t.amount)}</span></label></li>
		{/each}
	</ul>
	{#if list.length > most}<Button kind="quiet" onclick={() => (most += 30)}>More money that came in</Button>{/if}
	<p class="hint">The money you pick counts as paid back, not as income.</p>
	{#snippet foot()}
		<Button kind="quiet" onclick={onclose}>Cancel</Button>
		<Button kind="main" {busy} disabled={store.offline} onclick={save}>Mark paid</Button>
	{/snippet}
</Sheet>

<style>
	ul { list-style: none; margin: 0; padding: 0; display: grid; }
	label { display: flex; align-items: center; gap: 12px; min-height: 52px; padding: 4px 8px; border-radius: var(--r-md); cursor: pointer; font-size: 14px; }
	label.on { background: var(--fill-hover); }
	@media (hover: hover) { label:hover { background: var(--fill-hover); } }
	input { width: 18px; height: 18px; margin: 0; flex: none; accent-color: var(--accent); }
	.nm { flex: 1; min-width: 0; overflow-wrap: anywhere; }
	small { display: block; color: var(--dim-2); font-size: 12px; }
	.num { white-space: nowrap; }
	.hint { margin: 8px; color: var(--dim-2); font-size: 12px; }
</style>
