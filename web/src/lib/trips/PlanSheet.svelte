<script lang="ts">
	import Button from '#lib/ui/Button.svelte';
	// Plan a trip (or edit one): name, where, dates (with quick picks), an optional budget and budgets per
	// category. Says how many payments the dates take in, and warns about an overlap in words.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { untrack } from 'svelte';
	import { tick } from 'svelte';
	import { settled } from '#lib/modal.ts';
	import Sheet from '#lib/ui/Sheet.svelte';
	import RangeCalendar from '#lib/ui/RangeCalendar.svelte';
	import { store, M } from '#lib/store.svelte.ts';
	import { overlapOf, paymentsIn, quickRanges, rangeLabel } from './trips';

	let { trip = null, onclose, onsaved }: { trip?: any; onclose: () => void; onsaved?: (id: string) => void } = $props();
	const init = untrack(() => trip);
	let name = $state(init?.name ?? '');
	let place = $state(init?.place ?? '');
	let start = $state(init?.start ?? '');
	let end = $state(init?.end ?? '');
	let budget = $state<string>(init?.ownBudget != null ? String(init.ownBudget) : '');
	// category budgets: [{category, amount}]
	let cats = $state<{ category: string; amount: string }[]>(
		(init?.byCategory ?? []).filter((c: any) => c.budget != null).map((c: any) => ({ category: c.category, amount: String(c.budget) }))
	);
	let saving = $state(false);

	const year = new Date().getFullYear();
	const quick = $derived(quickRanges(store.today));
	const joining = $derived(paymentsIn(store.transactions, start, end, init?.id ?? null).length);
	const overlap = $derived(overlapOf(store.trips, start, end, init?.id ?? null));
	const future = $derived(!!start && start > store.today);
	const catTotal = $derived(cats.reduce((a, c) => a + (Number(c.amount) || 0), 0));
	const names = $derived([...new Set<string>(store.categories.map((c: any) => c.name))].sort((a, b) => a.localeCompare(b)));
	const nameTaken = $derived(!!name.trim() && store.trips.some((t: any) => t.id !== init?.id && t.name.toLowerCase() === name.trim().toLowerCase()));
	const problem = $derived(
		!name.trim() ? 'Give the trip a name.' : nameTaken ? 'There is already a trip with this name.' : !start || !end ? 'Pick the dates.' : start > end ? 'The trip ends before it starts.' : overlap ? `These dates overlap ${overlap.name} (${rangeLabel(overlap.start, overlap.end, year)}).` : ''
	);
	const r = (n: number) => '₹' + M.formatGrouped(n);

	async function save() {
		if (problem || saving) return;
		saving = true;
		const b = budget.trim() ? Number(budget.replace(/[,₹\s]/g, '')) : null;
		const nm = name.trim();
		if (init) await store.editTrip(init.id, nm, start, end, place.trim(), b);
		else await store.createTrip(nm, start, end, place.trim(), b);
		// the new trip's id comes with the next snapshot
		let id = init?.id ?? null;
		for (let i = 0; i < 30 && id == null; i++) {
			id = store.trips.find((t: any) => t.name.toLowerCase() === nm.toLowerCase())?.id ?? null;
			if (id == null) await new Promise((z) => setTimeout(z, 150));
		}
		if (id != null) {
			const keep = new Set(cats.filter((c) => c.category && c.amount.trim()).map((c) => c.category));
			for (const c of cats) if (c.category && c.amount.trim()) await store.setTripBudget(id, c.category, Number(c.amount.replace(/[,₹\s]/g, '')));
			for (const c of init?.byCategory ?? []) if (c.budget != null && !keep.has(c.category)) await store.setTripBudget(id, c.category, null);
		}
		saving = false;
		onclose();
		await tick();
		await settled();
		if (id != null) onsaved?.(id);
	}
</script>

<Sheet title={init ? 'Edit trip' : 'Plan a trip'} sub={init ? init.name : 'Payments in its dates join it by themselves'} {onclose}>
	<div class="form">
		<label class="f">
			<span>Trip name</span>
			<input bind:value={name} placeholder="Goa" autocomplete="off" />
		</label>
		<label class="f">
			<span>Where <i>optional</i></span>
			<input bind:value={place} placeholder="North Goa" autocomplete="off" />
		</label>
		<div class="f">
			<span>Dates</span>
			<div class="chips">
				{#each quick as q (q.label)}<button type="button" class="chip" class:on={start === q.start && end === q.end} onclick={() => { start = q.start; end = q.end; }}>{q.label}</button>{/each}
			</div>
			<RangeCalendar from={start} to={end} today={store.today} onchange={(f, t) => { start = f; end = t; }} />
			{#if start && end && start <= end && !overlap}
				<p class="hint">
					{#if future}Payments on these dates will join as they happen.
					{:else}{joining} {joining === 1 ? 'payment' : 'payments'} on these dates will join{start <= store.today && end >= store.today ? ', and new ones as they happen' : ''}.{/if}
				</p>
			{/if}
		</div>
		<label class="f">
			<span>Budget <i>optional</i></span>
			<span class="money"><b>₹</b><input inputmode="decimal" bind:value={budget} placeholder={catTotal ? String(catTotal) : '30000'} /></span>
		</label>
		<div class="f">
			<span>Budget by category <i>optional</i></span>
			{#each cats as c, i (i)}
				<div class="cat">
					<select bind:value={c.category} aria-label="Category">
						<option value="">Pick a category</option>
						{#each names as n (n)}<option value={n}>{n}</option>{/each}
					</select>
					<span class="money sm"><b>₹</b><input inputmode="decimal" bind:value={c.amount} aria-label="Amount" /></span>
					<button type="button" class="x" aria-label="Remove" onclick={() => (cats = cats.filter((_, k) => k !== i))}>×</button>
				</div>
			{/each}
			<button type="button" class="link" onclick={() => (cats = [...cats, { category: '', amount: '' }])}>+ Add a category budget</button>
			{#if catTotal && !budget.trim()}<p class="hint">The categories add up to {r(catTotal)}; that is the trip's budget.</p>{/if}
		</div>
	</div>
	{#snippet foot()}
		<span class="why">{problem}</span>
		<Button onclick={onclose}>Cancel</Button>
		<Button kind="main" disabled={!!problem || saving} onclick={save}>{saving ? 'Saving…' : init ? 'Save trip' : 'Create trip'}</Button>
	{/snippet}
</Sheet>

<style>
	.form { display: grid; gap: 16px; padding-bottom: 6px; }
	.f { display: grid; gap: 6px; font-size: 12px; color: var(--dim-1); font-weight: 600; }
	.f i { font-style: normal; font-weight: 400; color: var(--dim-3); }
	input, select { height: 42px; padding: 0 12px; border: 0; border-radius: var(--r-md); background: var(--surface); color: var(--fg); font: inherit; font-size: 14px; font-weight: 400; min-width: 0; box-sizing: border-box; width: 100%; }
	input:focus, select:focus { outline: none; box-shadow: 0 0 0 2px var(--focus); }
	.chips { display: flex; gap: 6px; flex-wrap: wrap; }
	.chip { height: 30px; padding: 0 12px; border: 0; border-radius: var(--r-pill); background: var(--chip); color: var(--fg); font: inherit; font-size: 12px; font-weight: 600; cursor: pointer; }
	@media (pointer: coarse) { .chip { height: 44px; padding: 0 16px; font-size: 13px; } .link { min-height: 44px; } }
	.chip.on { background: var(--accent-container); color: var(--accent-text); }
	@media (hover: hover) { .chip:hover { background: var(--accent-container); color: var(--accent-text); } }
	.hint { margin: 0; font-size: 12px; font-weight: 400; color: var(--dim-2); }
	.money { display: flex; align-items: center; gap: 6px; height: 42px; padding: 0 12px; border-radius: var(--r-md); background: var(--surface); }
	.money:focus-within { box-shadow: 0 0 0 2px var(--focus); }
	.money b { color: var(--dim-3); }
	.money input { height: 100%; padding: 0; background: none; font-family: var(--mono); font-weight: 700; }
	.money input:focus { box-shadow: none; }
	.cat { display: grid; grid-template-columns: minmax(0, 1fr) 130px auto; gap: 6px; align-items: center; }
	.money.sm { height: 42px; }
	.x { width: 32px; height: 32px; border: 0; border-radius: var(--r-md); background: none; color: var(--dim-3); font-size: 18px; cursor: pointer; }
	@media (hover: hover) { .x:hover { background: var(--fill-hover); color: var(--debit); } }
	.link { justify-self: start; border: 0; background: none; padding: 0; color: var(--accent); font: inherit; font-size: 13px; font-weight: 700; cursor: pointer; }
	.why { flex: 1; align-self: center; color: var(--dim-2); font-size: 12px; }
	@media (max-width: 899px) { }
</style>
