<script lang="ts">
	// One item of a bill: who had it, and how they share it. The item comes first, then its people. Nobody is
	// picked before the user says so. The one sheet for the split of a payment and of a photo.
	import Button from '#lib/ui/Button.svelte';
	import Segment from '#lib/ui/Segment.svelte';
	import Sheet from '#lib/ui/Sheet.svelte';
	import PeoplePicker from '#lib/people/PeoplePicker.svelte';
	import { money as r } from '#lib/format.ts';
	import { lineShares } from './maths.ts';
	import * as S from './state.ts';

	let { draft = $bindable(), row, bad = '', gap = 0, color, next, onnext, onunclub, onclose }: {
		draft: S.Draft;
		row: S.Row;
		/** What is wrong with the typed parts, and what is left to give. */
		bad?: string;
		gap?: number;
		color: (name: string) => string;
		/** The next item that nobody has yet. */
		next?: S.Row;
		onnext?: () => void;
		onunclub?: () => void;
		onclose: () => void;
	} = $props();

	let picker = $state<PeoplePicker>();
	const tick = $derived(draft.items.find((t) => t.line === row.line) ?? { line: row.line, people: [], mode: 'even' as S.Mode, values: {} });
	const parts = $derived(Object.fromEntries((lineShares(draft, row.line as number, row.amount) as { name: string; amount: number }[]).map((p) => [p.name, p.amount])));
	const MODES = $derived<{ id: S.Mode; label: string }[]>([{ id: 'even', label: 'Equal' }, { id: 'percent', label: '%' }, { id: 'amount', label: '₹' }, { id: 'shares', label: Number(row.qty) > 1 ? 'Pieces' : 'Shares' }]);
	const unit = $derived(tick.mode === 'percent' ? '%' : tick.mode === 'shares' ? '×' : '₹');
	const first = (n: string) => n.split(' ')[0];
	const flip = (n: string) => (draft = S.pick(draft, row.line, n));
	const all = $derived(['You', ...draft.people]);
	const allOn = $derived(draft.people.length > 0 && all.every((n) => tick.people.includes(n)));
	function everyone() {
		for (const n of all) if (tick.people.includes(n) === allOn) draft = S.toggle(draft, row.line, n);
	}
	function done(then: () => void) {
		picker?.finish();
		then();
	}
</script>

<Sheet title={row.description} sub="{r(row.amount)}{Number(row.qty) > 1 && row.rate ? ` · ${row.qty} × ${r(row.rate)}` : ''} · who had it?" {onclose}>
	{#if draft.people.length > 1}<div class="quick"><Button small kind="quiet" onclick={everyone}>{allOn ? 'Nobody' : `All ${all.length} of you`}</Button></div>{/if}
	{#key row.line}<PeoplePicker bind:this={picker} on={tick.people} first={all} ontoggle={flip} {color} />{/key}
	{#if tick.people.length > 1 || (tick.people.length === 1 && tick.mode === 'amount')}
		<section class="how" aria-label="How they share it">
			<Segment full label="How they share it" value={tick.mode} onpick={(m) => (draft = S.setMode(draft, row.line, row.amount, m))} options={MODES} />
			{#if tick.mode !== 'even'}
				<ul>
					{#each tick.people as n (n)}
						<li><span class="nm">{n}</span>
							<label><input type="number" inputmode="decimal" min="0" step="any" value={tick.values[n] ?? 0} oninput={(e) => (draft = S.setValue(draft, row.line, n, Number(e.currentTarget.value)))} aria-label="{n}, {unit}" /><span>{unit}</span></label>
							{#if tick.mode !== 'amount'}<span class="num got">{r(parts[n] ?? 0)}</span>{/if}</li>
					{/each}
				</ul>
			{/if}
		</section>
	{/if}
	{#snippet foot()}
		<div class="say" class:bad role="status">
			{#if bad}<span>{bad}</span>{#if gap > 0}{#each tick.people as n (n)}<Button small onclick={() => (draft = S.setValue(draft, row.line, n, Math.round(((tick.values[n] ?? 0) + gap) * 100) / 100))}>To {first(n)}</Button>{/each}{/if}
			{:else if !tick.people.length}Pick who had it.
			{:else if tick.people.length === 1}{first(tick.people[0])}: {r(row.amount)}
			{:else if tick.mode === 'even'}{r(row.amount / tick.people.length)} each
			{:else}Adds up to {r(row.amount)}{/if}
		</div>
		{#if onunclub}<Button onclick={onunclub}>Split them again</Button>{/if}
		{#if next && onnext && tick.people.length && !bad}
			<Button onclick={() => done(onclose)}>Done</Button><Button kind="main" onclick={() => done(onnext)}>Next item</Button>
		{:else}<Button kind="main" onclick={() => done(onclose)}>Done</Button>{/if}
	{/snippet}
</Sheet>

<style>
	.quick { display: flex; justify-content: flex-end; }
	.how { position: sticky; bottom: 0; display: grid; gap: 8px; margin-top: 12px; padding: 12px 0 4px; background: inherit; }
	ul { list-style: none; margin: 0; padding: 0; }
	li { display: flex; align-items: center; gap: 10px; min-height: 48px; }
	.nm { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; }
	label { display: inline-flex; align-items: center; gap: 4px; color: var(--dim-2); }
	input { width: 5.5em; height: 40px; padding: 0 10px; border-radius: var(--r-md); background: var(--surface); color: var(--fg); font-size: 16px; text-align: right; font-variant-numeric: tabular-nums; }
	.got { min-width: 5em; text-align: right; color: var(--dim-1); font-size: 13px; }
	.say { flex: 1; min-width: 0; display: flex; flex-wrap: wrap; align-items: center; gap: 6px; font-size: 13px; color: var(--dim-1); }
	.say.bad { color: var(--pending); }
</style>
