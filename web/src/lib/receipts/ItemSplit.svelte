<script lang="ts">
	import PeopleSheet from '#lib/people/PeopleSheet.svelte';
	import Segment from '#lib/ui/Segment.svelte';
	// The split of one bill item (or one club of items), inside the bill: who
	// has it, and how: evenly, by percent, by number of shares, or by amount.
	// A live line shows that it adds up to the price. Nothing is saved here: the
	// bill's Save bar sends the whole split.
	import { M } from '#lib/store.svelte.ts';
	import * as S from '#lib/split/state.ts';
	import { lineShares, personInitials, splitColor } from '#lib/split/maths.ts';
	import { buzz } from '#lib/motion.ts';
	import Icon from '#lib/ui/Icon.svelte';

	let {
		draft = $bindable(),
		rowKey,
		amount,
		title,
		isClub = false,
		qty = 1,
		onunclub
	}: {
		draft: S.Draft;
		rowKey: number | string;
		amount: number;
		title: string;
		isClub?: boolean;
		/** How many were bought: shares are then pieces. */
		qty?: number;
		onunclub?: () => void;
	} = $props();

	const tick = $derived(draft.items.find((t) => t.line === rowKey) ?? null);
	const everyone = $derived(['You', ...draft.people]);
	const mode = $derived<S.Mode>(tick?.mode ?? 'even');
	const rs = (n: number) => '₹' + M.formatGrouped(Number(n) || 0);
	const pieces = $derived(!isClub && qty > 1 && Number.isInteger(qty));
	const MODES = $derived<[S.Mode, string, 'equals' | 'percent' | 'layers' | 'rupee'][]>([['even', 'Even', 'equals'], ['percent', 'Percent', 'percent'], ['shares', pieces ? 'Pieces' : 'Shares', 'layers'], ['amount', 'Amount', 'rupee']]);
	const unit = $derived(mode === 'percent' ? '%' : mode === 'shares' ? '×' : '₹');
	const parts = $derived(Object.fromEntries(lineShares(draft, rowKey as number, amount).map((p: any) => [p.name, p.amount])));
	const total = $derived(tick ? tick.people.reduce((a, n) => a + (Number(tick.values[n]) || 0), 0) : 0);
	// "adds up": percent 100, amount = the price; shares and even always do.
	const gap = $derived(mode === 'percent' ? Math.round((100 - total) * 100) / 100 : mode === 'amount' ? Math.round((amount - total) * 100) / 100 : 0);
	const ok = $derived(Math.abs(gap) < 0.01);
	let adding = $state(false);

	function flip(n: string) {
		draft = S.toggle(draft, rowKey, n);
		buzz('tap');
	}
	function setMode(m: S.Mode) {
		draft = S.setMode(draft, rowKey, amount, m);
		buzz('tap');
	}
	/** A name from the list: on this item, or off it again. */
	function pick(n: string) {
		if (!n) return;
		if (!draft.people.includes(n)) draft = S.addPerson(draft, n);
		else if (tick?.people.includes(n)) return flip(n);
		if (!tick?.people.includes(n)) draft = S.toggle(draft, rowKey, n);
		buzz('tap');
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
		<button class="chip add" onclick={() => (adding = true)}>+ Add</button>
	</div>

	<div><Segment label="How to split" value={mode} onpick={setMode} options={MODES.map(([id, label, icon]) => ({ id, label, icon }))} /></div>

	{#if tick && tick.people.length}
		<ul class="vals">
			{#each tick.people as n (n)}
				<li>
					<span class="nm">{n}</span>
					{#if mode === 'shares'}
						<span class="step">
							<button type="button" aria-label="One less for {n}" disabled={!(Number(tick.values[n]) > 0)} onclick={() => { draft = S.setValue(draft, rowKey, n, Math.max(0, (Number(tick.values[n]) || 0) - 1)); buzz('tap'); }}>−</button>
							<label class="val"><input inputmode="decimal" value={tick.values[n] ?? ''} aria-label="{n}, {pieces ? 'pieces' : 'shares'}" onchange={(e) => (draft = S.setValue(draft, rowKey, n, Number(e.currentTarget.value)))} /></label>
							<button type="button" aria-label="One more for {n}" onclick={() => { draft = S.setValue(draft, rowKey, n, (Number(tick.values[n]) || 0) + 1); buzz('tap'); }}>+</button>
						</span>
					{:else if mode !== 'even'}
						<label class="val"><input inputmode="decimal" value={tick.values[n] ?? ''} aria-label="{n}, {unit}"
							onchange={(e) => (draft = S.setValue(draft, rowKey, n, Number(e.currentTarget.value)))} /><span>{unit}</span></label>
					{/if}
					<span class="num got">{rs(parts[n] ?? 0)}</span>
				</li>
			{/each}
		</ul>
		<p class="live" class:off={!ok}>
			{#if mode === 'percent'}{total}% of 100%{:else if mode === 'amount'}{rs(total)} of {rs(amount)}{:else if mode === 'shares'}{pieces ? `${total} of ${qty} given` : `${total} share${total === 1 ? '' : 's'} of ${rs(amount)}`}{:else}{rs(amount)} shared evenly{/if}
			{#if !ok}<b>{gap > 0 ? 'short' : 'over'} by {mode === 'percent' ? Math.abs(gap) + '%' : rs(Math.abs(gap))}</b>{:else}<span aria-hidden="true"> ✓</span>{/if}
		</p>
	{:else}
		<p class="live off">Nobody has this yet: it stays with you.</p>
	{/if}
	{#if isClub && onunclub}<button class="link" onclick={onunclub}>Split these items one by one again</button>{/if}
</div>

{#if adding}<PeopleSheet title="Who had {title}?" on={(tick?.people ?? []).filter((n) => n !== 'You')} ontoggle={pick} color={(n) => splitColor(n, everyone)} onclose={() => (adding = false)} />{/if}

<style>
	.panel {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		container-type: inline-size;
		gap: 10px;
		padding: 10px 4px 12px;
		margin: 2px 0 6px;
		border-top: 1px dashed var(--sep);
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
	/* A phone: all four ways fit, and the amount stays on the paper. */
	@container (max-width: 420px) {
		.panel > div :global(.seg) { display: flex; }
		.panel > div :global(.seg button) { flex: 1 1 auto; padding: 0 4px; }
		.panel > div :global(.seg svg) { display: none; }
		.vals li { gap: 6px; }
		.step .val input { width: 3.2em; padding: 0 4px; text-align: center; }
		.got { min-width: 0; }
	}
	.step { display: inline-flex; align-items: center; gap: 4px; }
	.step button { width: 40px; height: 40px; border: 0; border-radius: 50%; background: var(--fill-hover); color: var(--fg); font-size: 20px; line-height: 1; cursor: pointer; }
	.step button:active { transform: scale(0.92); }
	.step button:disabled { opacity: 0.35; }
	.chip.add {
		--c: var(--dim-3, #888);
		padding: 3px 14px;
		border-style: dashed;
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
		color: var(--pending);
	}
</style>
