<script lang="ts">
	// The split of one bill item (or one club of items), inside the bill: who
	// has it, and how: evenly, by percent, by number of shares, or by amount.
	// A live line shows that it adds up to the price. Nothing is saved here: the
	// bill's Save bar sends the whole split.
	import { M } from '#lib/store.svelte.ts';
	import * as S from '#lib/split/state.ts';
	import { lineShares, personInitials, splitColor } from '#lib/split/maths.ts';
	import { glide, buzz } from '#lib/motion.ts';
	import Icon from '#lib/ui/Icon.svelte';

	let {
		draft = $bindable(),
		rowKey,
		amount,
		title,
		known = [],
		isClub = false,
		onunclub
	}: {
		draft: S.Draft;
		rowKey: number | string;
		amount: number;
		title: string;
		known?: string[];
		isClub?: boolean;
		onunclub?: () => void;
	} = $props();

	const tick = $derived(draft.items.find((t) => t.line === rowKey) ?? null);
	const everyone = $derived(['You', ...draft.people]);
	const mode = $derived<S.Mode>(tick?.mode ?? 'even');
	const rs = (n: number) => '₹' + M.formatGrouped(Math.round((Number(n) || 0) * 100) / 100);
	const MODES: [S.Mode, string, 'equals' | 'percent' | 'layers' | 'rupee'][] = [['even', 'Even', 'equals'], ['percent', 'Percent', 'percent'], ['shares', 'Shares', 'layers'], ['amount', 'Amount', 'rupee']];
	const unit = $derived(mode === 'percent' ? '%' : mode === 'shares' ? '×' : '₹');
	const parts = $derived(Object.fromEntries(lineShares(draft, rowKey as number, amount).map((p: any) => [p.name, p.amount])));
	const total = $derived(tick ? tick.people.reduce((a, n) => a + (Number(tick.values[n]) || 0), 0) : 0);
	// "adds up": percent 100, amount = the price; shares and even always do.
	const gap = $derived(mode === 'percent' ? Math.round((100 - total) * 100) / 100 : mode === 'amount' ? Math.round((amount - total) * 100) / 100 : 0);
	const ok = $derived(Math.abs(gap) < 0.01);
	let newName = $state('');
	let adding = $state(false);
	const listId = `is-${Math.random().toString(36).slice(2, 8)}`;

	function flip(n: string) {
		draft = S.toggle(draft, rowKey, n);
		buzz('tap');
	}
	function setMode(m: S.Mode) {
		draft = S.setMode(draft, rowKey, amount, m);
		buzz('tap');
	}
	function addPerson() {
		const n = newName.trim().replace(/\s+/g, ' ');
		newName = '';
		adding = false;
		if (!n || /^(you|me)$/i.test(n)) return;
		const have = draft.people.find((x) => x.toLowerCase() === n.toLowerCase()) ?? n;
		if (!draft.people.includes(have)) draft = S.addPerson(draft, have);
		if (!tick?.people.includes(have)) draft = S.toggle(draft, rowKey, have);
	}
</script>

<div class="panel" role="group" aria-label="Split {title}">
	<div class="who" role="group" aria-label="Who has it">
		{#each everyone as n (n)}
			{@const on = !!tick?.people.includes(n)}
			<button class="chip" class:on style="--c: {splitColor(n, everyone)}" aria-pressed={on} onclick={() => flip(n)}>
				<span class="ini">{n === 'You' ? 'Y' : personInitials(n)}</span>{n}
			</button>
		{/each}
		{#if adding}
			<!-- svelte-ignore a11y_autofocus -->
			<input class="add-in" bind:value={newName} list={listId} placeholder="Name" maxlength="60" autofocus
				onkeydown={(e) => { if (e.key === 'Enter') addPerson(); if (e.key === 'Escape') { adding = false; newName = ''; } }}
				onblur={() => { if (newName.trim()) addPerson(); }} />
			<datalist id={listId}>{#each known as n (n)}<option value={n}></option>{/each}</datalist>
			{#each known.filter((n) => !everyone.includes(n)).slice(0, 6) as n (n)}
				<button class="chip add" onpointerdown={(e) => e.preventDefault()} onmousedown={(e) => e.preventDefault()} onclick={() => { newName = n; addPerson(); }}>+ {n}</button>
			{/each}
			<button class="chip add" onpointerdown={(e) => e.preventDefault()} onclick={() => { adding = false; newName = ''; }}>Cancel</button>
		{:else}
			<button class="chip add" onclick={() => (adding = true)}>+ Add</button>
		{/if}
	</div>

	<div class="modes" role="radiogroup" aria-label="How to split" use:glide={{ active: 'button.on', bg: 'var(--accent-container)', radius: 'var(--r-md)' }}>
		{#each MODES as [m, label, ic] (m)}
			<button role="radio" aria-checked={mode === m} class:on={mode === m} title={label} onclick={() => setMode(m)}><Icon name={ic} size={16} /><span class="ml">{label}</span></button>
		{/each}
	</div>

	{#if tick && tick.people.length}
		<ul class="vals">
			{#each tick.people as n (n)}
				<li>
					<span class="nm">{n}</span>
					{#if mode !== 'even'}
						<label class="val"><input inputmode="decimal" value={tick.values[n] ?? ''} aria-label="{n}, {unit}"
							onchange={(e) => (draft = S.setValue(draft, rowKey, n, Number(e.currentTarget.value)))} /><span>{unit}</span></label>
					{/if}
					<span class="num got">{rs(parts[n] ?? 0)}</span>
				</li>
			{/each}
		</ul>
		<p class="live" class:off={!ok}>
			{#if mode === 'percent'}{total}% of 100%{:else if mode === 'amount'}{rs(total)} of {rs(amount)}{:else if mode === 'shares'}{total} share{total === 1 ? '' : 's'} of {rs(amount)}{:else}{rs(amount)} shared evenly{/if}
			{#if !ok}<b>{gap > 0 ? 'short' : 'over'} by {mode === 'percent' ? Math.abs(gap) + '%' : rs(Math.abs(gap))}</b>{:else}<span aria-hidden="true"> ✓</span>{/if}
		</p>
	{:else}
		<p class="live off">Nobody has this yet: it stays with you.</p>
	{/if}
	{#if isClub && onunclub}<button class="link" onclick={onunclub}>Split these items one by one again</button>{/if}
</div>

<style>
	.panel {
		display: grid;
		gap: 10px;
		padding: 10px 4px 12px;
		margin: 2px 0 6px;
		border-top: 1px dashed var(--line, rgba(127, 127, 127, 0.3));
	}
	.who {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}
	.chip {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		min-height: 40px;
		padding: 3px 12px 3px 4px;
		border-radius: 999px;
		border: 1.5px solid color-mix(in srgb, var(--c) 40%, transparent);
		background: none;
		color: var(--dim-1);
		font-size: 13px;
		font-weight: 600;
		transition: background-color var(--t-fast) linear, transform var(--t-fast) var(--ease-settle);
	}
	.chip:active {
		transform: scale(0.95);
	}
	.chip.on {
		background: color-mix(in srgb, var(--c) 24%, transparent);
		border-color: var(--c);
		color: var(--fg);
	}
	.ini {
		display: inline-grid;
		place-items: center;
		width: 30px;
		height: 30px;
		border-radius: 50%;
		background: var(--c);
		color: #fff;
		font-size: 11px;
		font-weight: 700;
	}
	.chip.add {
		--c: var(--dim-3, #888);
		padding: 3px 14px;
		border-style: dashed;
	}
	.add-in {
		width: 9em;
		min-height: 40px;
		padding: 0 12px;
		border-radius: 999px;
		border: 1px solid var(--line, rgba(127, 127, 127, 0.3));
		background: var(--surface);
		color: inherit;
		font-size: 16px;
	}
	.modes {
		display: inline-flex;
		justify-self: start;
		gap: 2px;
		padding: 3px;
		border-radius: var(--r-md);
		background: var(--chip);
		max-width: 100%;
	}
	.modes button {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		min-height: 36px;
		padding: 0 12px;
		border-radius: var(--r-sm);
		font-size: 13px;
		font-weight: 600;
		color: var(--dim-1);
	}
	.modes button.on {
		background: transparent;
		color: var(--accent-ink, var(--accent));
	}
	.vals {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 4px;
	}
	.vals li {
		display: flex;
		align-items: center;
		gap: 10px;
		min-height: 40px;
	}
	.nm {
		flex: 1;
		min-width: 0;
		font-size: 14px;
		font-weight: 600;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.val {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		color: var(--dim-2);
		font-size: 13px;
	}
	.val input {
		width: 5.5em;
		height: 40px;
		padding: 0 10px;
		border-radius: var(--r-md);
		background: var(--surface);
		color: var(--fg);
		font-size: 16px;
		text-align: right;
		font-variant-numeric: tabular-nums;
	}
	.got {
		min-width: 5em;
		text-align: right;
		color: var(--dim-1);
		font-size: 13px;
	}
	.live {
		margin: 0;
		font-size: 12px;
		color: var(--credit, var(--dim-2));
	}
	.live.off {
		color: var(--warn);
	}
	@media (max-width: 420px) {
		.ml {
			display: none;
		}
		.modes button {
			min-width: 44px;
			justify-content: center;
		}
	}
</style>
