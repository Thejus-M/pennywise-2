<script lang="ts">
	// The laptop filter: one row of buttons above the list, each opening a small
	// popover (Date, Show, Accounts, Amount, Category). A button shows what is set,
	// in the accent tint; with nothing set it shows the group's name. The list keeps
	// the full width; the picked filters stay as chips under the row (the page).
	import { Popover } from 'bits-ui';
	import Icon from '#lib/ui/Icon.svelte';
	import { store, M } from '#lib/store.svelte.ts';
	import { NO_CATEGORY, UNCATEGORIZED, UNCATEGORIZED_LABEL } from '#lib/categories.ts';
	import DateFilter from './DateFilter.svelte';
	import ShowFilters from './ShowFilters.svelte';
	import AccountStrip from './AccountStrip.svelte';
	import AmountFilter from './AmountFilter.svelte';
	import KindFilter from './KindFilter.svelte';
	import { FILTER_KINDS, kindList, MORE_PARTS } from '#lib/more-filters.ts';
	import CategoryList from './CategoryList.svelte';

	const f = $derived(store.filter);
	const SHOW_PARTS = ['dir', 'tracked', 'transfers', 'pending', 'bill', 'refund', 'ai', ...MORE_PARTS.map((p) => p.part)];

	const dateText = $derived(
		f.month === '30d'
			? 'Last 30 days'
			: f.month
				? '' // the month bar shows it
				: f.from || f.to
					? (f.from ? M.formatDate(f.from) : '…') + ' – ' + (f.to ? M.formatDate(f.to) : '…')
					: ''
	);
	const showN = $derived(SHOW_PARTS.filter((p) => (f[p] || 'any') !== 'any').length);
	const kinds = $derived(kindList(f.kinds));
	const kindText = $derived(kinds.length ? FILTER_KINDS.find((k) => k.id === kinds[0])!.label + (kinds.length > 1 ? ` +${kinds.length - 1}` : '') : '');
	const acctN = $derived(f.accounts.length);
	const amountText = $derived(
		f.min != null && f.max != null
			? `₹${M.formatGrouped(f.min)}–${M.formatGrouped(f.max)}`
			: f.min != null
				? `Over ₹${M.formatGrouped(f.min)}`
				: f.max != null
					? `Under ₹${M.formatGrouped(f.max)}`
					: ''
	);
	const catName = (c: string) => (c === UNCATEGORIZED ? UNCATEGORIZED_LABEL : c === NO_CATEGORY ? NO_CATEGORY : c);
	const pickText = (p: { c: string; s: string }) => catName(p.c) + (p.s ? ' › ' + (p.s === '(none)' ? 'No sub' : p.s) : '');
	const catText = $derived(
		store.picks.length === 0 ? '' : store.picks.length === 1 ? pickText(store.picks[0]) : `${catName(store.picks[0].c)} +${store.picks.length - 1}`
	);

	let open = $state('');
	const groups = $derived([
		{ id: 'date', name: 'Date', text: dateText },
		{ id: 'kind', name: 'Type', text: kindText },
		{ id: 'category', name: 'Category', text: catText },
		{ id: 'show', name: 'Show', text: showN ? `Show · ${showN}` : '' },
		{ id: 'accounts', name: 'Accounts', text: acctN ? (acctN === 1 ? '1 account' : `${acctN} accounts`) : '' },
		{ id: 'amount', name: 'Amount', text: amountText }
	]);
</script>

<div class="bar" role="toolbar" aria-label="Filters">
	{#each groups as g (g.id)}
		<Popover.Root open={open === g.id} onOpenChange={(v) => (open = v ? g.id : open === g.id ? '' : open)}>
			<Popover.Trigger class={'fbtn' + (g.text ? ' set' : '')}>
				<span class="t">{g.text || g.name}</span>
				<Icon name="down" size={14} />
			</Popover.Trigger>
			<Popover.Portal>
				<Popover.Content class="fpop {g.id}" sideOffset={6} align="start" collisionPadding={12} trapFocus={false}>
					{#if g.id === 'date'}<DateFilter />
					{:else if g.id === 'kind'}<KindFilter />
					{:else if g.id === 'show'}<ShowFilters />
					{:else if g.id === 'accounts'}<AccountStrip />
					{:else if g.id === 'amount'}<AmountFilter />
					{:else}<CategoryList />{/if}
				</Popover.Content>
			</Popover.Portal>
		</Popover.Root>
	{/each}
	{#if store.filterCount > 0}<button class="clear" onclick={() => store.resetFilters()}>Clear all</button>{/if}
</div>

<style>
	.bar {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px;
	}
	.bar :global(.fbtn) {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		height: 32px;
		max-width: 220px;
		padding: 0 10px 0 12px;
		border-radius: var(--r-pill);
		background: var(--chip);
		color: var(--dim-1);
		font-size: 13px;
		font-weight: 600;
	}
	.bar :global(.fbtn .t) {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	@media (hover: hover) { .bar :global(.fbtn:hover) {
		background: var(--fill-hover);
	} }
	.bar :global(.fbtn[data-state='open']) {
		box-shadow: inset 0 0 0 1px var(--accent);
		color: var(--fg);
	}
	.bar :global(.fbtn.set) {
		background: var(--accent-container);
		color: var(--accent-text);
	}
	.clear {
		margin-left: 4px;
		min-height: 32px;
		color: var(--accent-text);
		font-weight: 700;
		font-size: 13px;
	}
	:global(.fpop) {
		z-index: 40;
		width: 340px;
		max-width: calc(100vw - 24px);
		max-height: 72vh;
		overflow-y: auto;
		padding: 12px;
		border-radius: var(--radius-card);
		background: var(--bg);
		border: 1px solid var(--border-normal);
		box-shadow: 0 12px 40px rgb(0 0 0 / 0.35);
	}
	:global(.fpop.category) {
		width: 380px;
	}
</style>
