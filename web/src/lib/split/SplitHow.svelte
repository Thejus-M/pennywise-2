<script lang="ts">
	// How the whole bill is split: equally, by percent, by amount or by shares. One field for each person;
	// who has nothing typed shares the rest. Used on the split page and on every bill.
	// Nothing is saved here: `onpick` gives the new choice, null = by item.
	import Segment from '#lib/ui/Segment.svelte';
	import Button from '#lib/ui/Button.svelte';
	import { money } from '#lib/format.ts';
	import { personInitials } from './maths.ts';
	import { wholeParts, type Whole, type WholeMode } from './state.ts';

	let {
		whole,
		people,
		paid,
		items = false,
		color,
		onpick
	}: {
		whole: Whole | null;
		/** Everyone but me. */
		people: string[];
		paid: number;
		/** The bill has more than one line: it can be split by item too. */
		items?: boolean;
		color: (n: string) => string;
		onpick: (w: Whole | null) => void;
	} = $props();

	type Mode = WholeMode | 'items';
	const mode = $derived<Mode>(whole?.mode ?? (items ? 'items' : 'equal'));
	const options = $derived<{ id: Mode; label: string; title?: string }[]>([
		{ id: 'equal', label: 'Equal' },
		{ id: 'percent', label: '%', title: 'By percent' },
		{ id: 'amount', label: '₹', title: 'By amount' },
		{ id: 'shares', label: 'Shares', title: 'By number of shares' },
		...(items ? [{ id: 'items' as const, label: 'By item' }] : [])
	]);
	const parts = $derived(wholeParts(whole ?? { mode: 'equal', values: {} }, people, paid));
	const unit = $derived(mode === 'percent' ? '%' : mode === 'amount' ? '₹' : '×');
	const word = $derived(mode === 'percent' ? 'percent' : mode === 'amount' ? 'rupees' : 'shares');
	const show = (v: number) => String(Math.round(v * 100) / 100);

	// What was typed in the other ways, for when the choice comes back.
	const kept: Partial<Record<Mode, Record<string, number>>> = {};
	function pick(m: Mode) {
		if (m === mode) return;
		if (whole) kept[whole.mode] = whole.values;
		raw = {};
		const here = Object.fromEntries(Object.entries(kept[m] ?? {}).filter(([n]) => n === 'You' || people.includes(n)));
		onpick(m === 'items' ? null : { mode: m, values: m === 'equal' ? {} : here });
	}

	// The text as it is typed ("33."), as long as it means the value.
	let raw = $state<Record<string, string>>({});
	const parse = (s: string): number | null => {
		const t = s.replace(/[₹%×,\s]/g, '');
		const n = Number(t);
		return t && t !== '.' && Number.isFinite(n) && n >= 0 ? n : null;
	};
	const text = (n: string) => {
		const v = whole?.values[n];
		return raw[n] !== undefined && parse(raw[n]) === (v ?? null) ? raw[n] : v === undefined ? '' : show(v);
	};
	function set(n: string, v: number | null) {
		if (!whole) return;
		const values = { ...whole.values };
		if (v === null) delete values[n];
		else values[n] = v;
		onpick({ ...whole, values });
	}
	const typedAll = $derived(['You', ...people].every((n) => whole?.values[n] !== undefined));
	const canTake = (n: string) => (whole?.values[n] ?? 0) + parts.left >= 0;
</script>

<section class="how" aria-label="How to split">
	<Segment full label="How to split" value={mode} onpick={pick} {options} />
	{#if mode === 'items'}
		<p class="say">Each item is shared by the people on it.</p>
	{:else if mode !== 'equal'}
		<ul>
			{#each ['You', ...people] as n (n)}
				<li>
					<span class="av" style="background:{color(n)}">{n === 'You' ? 'Y' : personInitials(n)}</span>
					<span class="nm">{n}</span>
					<label class="val">
						{#if mode === 'amount'}<span aria-hidden="true">{unit}</span>{/if}
						<input type="text" inputmode="decimal" autocomplete="off" enterkeyhint="next" value={text(n)} placeholder={show(parts.values[n])} aria-label="{n}, {word}"
							onfocus={(e) => e.currentTarget.select()}
							oninput={(e) => { raw[n] = e.currentTarget.value; set(n, parse(e.currentTarget.value)); }} />
						{#if mode !== 'amount'}<span aria-hidden="true">{unit}</span>{/if}
					</label>
					<span class="got num">{mode === 'amount' ? (paid ? Math.round((parts.amounts[n] / paid) * 1000) / 10 : 0) + '%' : money(parts.amounts[n])}</span>
				</li>
			{/each}
		</ul>
		<div class="say" class:bad={parts.problem} role="status">
			{#if parts.problem}
				<b>{parts.problem}</b>
				{#if typedAll && parts.left && mode !== 'shares'}<span class="give">{parts.left > 0 ? 'Give it to' : 'Take it from'}{#each ['You', ...people].filter(canTake) as n (n)}<Button small onclick={() => { raw = {}; set(n, Math.round(((whole?.values[n] ?? 0) + parts.left) * 100) / 100); }}>{n === 'You' ? 'You' : n.split(' ')[0]}</Button>{/each}</span>{/if}
			{:else}{`Adds up to ${money(paid)}.${typedAll ? '' : mode === 'shares' ? ' An empty field is one share.' : ' Empty fields share the rest equally.'}`}{/if}
		</div>
	{:else}
		<p class="say">{money(parts.amounts[people[0] ?? 'You'] ?? 0)} each.</p>
	{/if}
</section>

<style>
	.how { display: grid; gap: 8px; min-width: 0; }
	ul { list-style: none; margin: 0; padding: 0; display: grid; }
	li { display: grid; grid-template-columns: 28px minmax(0, 1fr) 112px minmax(76px, auto); align-items: center; gap: 10px; min-height: 52px; }
	.av { width: 28px; height: 28px; border-radius: 50%; display: grid; place-items: center; font-size: 11px; font-weight: 700; color: #111; }
	.nm { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; }
	.val { display: flex; align-items: center; gap: 4px; height: 44px; padding: 0 12px; border-radius: var(--r-md); background: var(--surface); box-shadow: inset 0 0 0 1px var(--border-normal); color: var(--dim-1); }
	.val:focus-within { box-shadow: inset 0 0 0 2px var(--accent); }
	.val input { flex: 1; min-width: 0; width: 100%; border: 0; outline: 0; padding: 0; background: none; color: var(--fg); font: inherit; font-size: 16px; font-variant-numeric: tabular-nums; text-align: right; }
	.val input::placeholder { color: var(--dim-1); opacity: 0.8; }
	.got { text-align: right; font-variant-numeric: tabular-nums; }
	.say { margin: 0; font-size: 13px; color: var(--dim-1); }
	.bad { color: var(--debit); }
	.give { display: inline-flex; flex-wrap: wrap; align-items: center; gap: 6px; margin-left: 8px; color: var(--fg); }
	@media (max-width: 359px) { li { grid-template-columns: 28px minmax(0, 1fr) 92px minmax(68px, auto); gap: 8px; } }
</style>
