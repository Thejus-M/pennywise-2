<script lang="ts">
	// The category group as a searchable list: "No category" and "Other
	// categories" first, then each category with its count. A picked category
	// opens its subcategories under it. Counts follow the other filters, so a
	// count is the number of rows the pick shows. One list for the toolbar
	// popover (laptop) and the filter sheet (phone).
	import { store } from '#lib/store.svelte.ts';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import { categoryCounts, NO_CATEGORY, UNCATEGORIZED, UNCATEGORIZED_LABEL } from '#lib/categories.ts';

	// The list stays open so several items can be picked.
	let q = $state('');

	type Cat = { name: string; n: number; subs: [string, number][] };
	const base = $derived(categoryCounts(store.beforeCategory, store.picks));
	const pins = [NO_CATEGORY, UNCATEGORIZED];
	const all = $derived<Cat[]>([
		...pins.map((n) => base.find((c) => c.name === n) ?? { name: n, n: 0, subs: [] }),
		...base.filter((c) => !pins.includes(c.name))
	]);
	const label = (name: string) => (name === UNCATEGORIZED ? UNCATEGORIZED_LABEL : name);
	const term = $derived(q.trim().toLowerCase());
	const shown = $derived(
		term
			? all.filter((c) => label(c.name).toLowerCase().includes(term) || c.subs.some(([s]) => s.toLowerCase().includes(term)))
			: all
	);
	const isPin = (name: string) => pins.includes(name);
	/** The subcategories worth listing: more than "no subcategory" alone. */
	const subsOf = (c: Cat) => (c.subs.length > 1 || (c.subs.length === 1 && c.subs[0][0] !== '(none)') ? c.subs : []);
	const has = (c: string, s = '') => store.picks.some((p) => p.c === c && p.s === s);
	const touched = (c: string) => store.picks.some((p) => p.c === c);
	const open = (c: Cat) => touched(c.name) || (!!term && subsOf(c).some(([s]) => s.toLowerCase().includes(term)));
	const subLabel = (s: string) => (s === '(none)' ? 'No subcategory' : s);

	const pick = (c: Cat) => store.togglePick(c.name);
	const pickSub = (c: Cat, s: string) => store.togglePick(c.name, s);
</script>

<div class="cl">
	<label class="find">
		<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="11" cy="11" r="6.5" /><path d="m16 16 4.5 4.5" /></svg>
		<input type="search" placeholder="Find a category" bind:value={q} aria-label="Find a category" />
	</label>
	{#if store.picks.length}
		<div class="sel">
			<span>{store.picks.length} selected</span>
			<button type="button" onclick={() => (store.picks = [])}>Clear</button>
		</div>
	{/if}
	<ul class="list" role="list">
		{#each shown as c (c.name)}
			{@const on = has(c.name)}
			{@const part = !on && touched(c.name)}
			<li>
				<button class="row" class:on class:part class:dead={c.n === 0 && !touched(c.name)} aria-pressed={on} onclick={() => pick(c)}>
					<span class="ic">
						{#if isPin(c.name)}<span class="q">?</span>{:else}<CatAvatar category={c.name} amount={-1} size={24} badge={false} />{/if}
					</span>
					<span class="nm">{label(c.name)}</span>
					<span class="n">{c.n}</span>
					<span class="ck" aria-hidden="true">{#if on}✓{:else if part}–{/if}</span>
				</button>
				{#if open(c)}
					<ul class="subs" role="list">
						{#each subsOf(c) as [s, n] (s)}
							{@const son = has(c.name, s)}
							<li>
								<button class="row sub" class:on={son} aria-pressed={son} onclick={() => pickSub(c, s)}>
									<span class="nm">{subLabel(s)}</span>
									<span class="n">{n}</span>
									<span class="ck" aria-hidden="true">{#if son}✓{/if}</span>
								</button>
							</li>
						{/each}
					</ul>
				{/if}
			</li>
		{:else}
			<li class="none">No category matches "{q}"</li>
		{/each}
	</ul>
</div>

<style>
	.cl {
		display: grid;
		gap: 8px;
		min-height: 0;
	}
	.find {
		position: relative;
		display: flex;
		align-items: center;
	}
	.find svg {
		position: absolute;
		left: 10px;
		width: 14px;
		height: 14px;
		fill: none;
		stroke: var(--dim-2);
		stroke-width: 2;
		stroke-linecap: round;
		pointer-events: none;
	}
	.find input {
		width: 100%;
		height: 36px;
		padding: 0 10px 0 30px;
		border-radius: var(--r-md);
		background: var(--chip);
		color: var(--fg);
		font-size: 14px;
	}
	.list,
	.subs {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.list {
		display: grid;
		gap: 1px;
		max-height: min(52vh, 420px);
		overflow-y: auto;
		overscroll-behavior: contain;
	}
	.row {
		display: flex;
		align-items: center;
		gap: 10px;
		width: 100%;
		min-height: 40px;
		padding: 0 10px;
		border-radius: var(--r-md);
		text-align: left;
		color: var(--fg);
		font-size: 14px;
	}
	@media (hover: hover) { .row:hover {
		background: var(--fill-hover);
	} }
	.row.on {
		background: var(--accent-container);
		color: var(--accent-text);
		font-weight: 700;
	}
	.row.dead {
		color: var(--dim-2);
	}
	.ic {
		display: inline-grid;
		place-items: center;
		width: 24px;
		height: 24px;
		flex: none;
	}
	.q {
		display: inline-grid;
		place-items: center;
		width: 24px;
		height: 24px;
		border-radius: 50%;
		background: var(--chip);
		color: var(--dim-1);
		font-weight: 700;
		font-size: 13px;
	}
	.nm {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.n {
		font-variant-numeric: tabular-nums;
		color: var(--dim-2);
		font-size: 12px;
	}
	.subs {
		margin: 1px 0 4px 34px;
		display: grid;
		gap: 1px;
		border-left: 2px solid var(--border-normal);
	}
	.row.sub {
		min-height: 34px;
		font-size: 13px;
	}
	.none {
		padding: 12px 10px;
		color: var(--dim-2);
		font-size: 13px;
	}
	@media (max-width: 899px) {
		.row {
			min-height: 44px;
		}
		.list {
			max-height: none;
		}
	}
	.sel {
		display: flex;
		align-items: center;
		justify-content: space-between;
		font-size: 12px;
		color: var(--dim-2);
	}
	.sel button {
		color: var(--accent);
		font-size: 12px;
	}
	.ck {
		width: 16px;
		text-align: center;
		color: var(--accent);
		font-weight: 700;
	}
</style>
