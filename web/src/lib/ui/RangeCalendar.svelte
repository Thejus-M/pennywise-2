<script lang="ts">
	// A first-day/last-day calendar, the same as the widget's Period calendar (Model.js does the date work).
	// Type the days (12 Nov, 12-11, 2025-11-12), or click the first day then the last (a third click starts
	// again; a double-click picks one day). Keys on the grid: arrows a day/week, PageUp/PageDown a month,
	// Home/End the week, T today, Enter/Space picks, Delete clears. The wheel turns the month.
	import { untrack } from 'svelte';
	import { M } from '#lib/store.svelte.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import { rise } from '#lib/motion.ts';

	let {
		from = '',
		to = '',
		today,
		onchange,
		ondone,
		quick = []
	}: { from?: string; to?: string; today: string; /** The quick periods: name, first day, last day. */ quick?: [string, string, string][]; onchange: (from: string, to: string) => void; ondone?: () => void } = $props();

	let cursor = $state(untrack(() => from || to || today));
	let month = $state(untrack(() => (from || to || today).slice(0, 7)));
	let hover = $state('');
	// the new month slides in from the side it came from
	let monthDir = $state(0);
	let lastMonth = untrack(() => (from || to || today).slice(0, 7));
	$effect(() => {
		const m = month;
		untrack(() => {
			monthDir = m > lastMonth ? 1 : m < lastMonth ? -1 : 0;
			lastMonth = m;
		});
	});
	let gridFocused = $state(false);
	const cells = $derived<{ iso: string; day: number; inMonth: boolean }[]>(M.calendarCells(month));
	// after the first pick, the hovered (or keyboard) day stands in for the last one
	const endDay = $derived(to || (from ? hover || (gridFocused ? cursor : '') : ''));
	const lo = $derived(endDay && endDay < from ? endDay : from);
	const hi = $derived(endDay && endDay < from ? from : endDay);

	let fromText = $state(untrack(() => (from ? M.formatDate(from) : '')));
	let toText = $state(untrack(() => (to ? M.formatDate(to) : '')));
	let fromFocus = false;
	let toFocus = false;
	$effect(() => {
		const f = from;
		untrack(() => { if (!fromFocus) fromText = f ? M.formatDate(f) : ''; });
	});
	$effect(() => {
		const t = to;
		untrack(() => { if (!toFocus) toText = t ? M.formatDate(t) : ''; });
	});
	// a day set from outside (a quick pick) brings its month into view
	$effect(() => {
		const f = from;
		untrack(() => { if (f && f.slice(0, 7) !== month && !gridFocused) setCursor(f); });
	});
	const bad = (s: string) => s.trim() !== '' && !M.parseDay(s, today);

	function setCursor(iso: string) {
		if (!iso) return;
		cursor = iso;
		if (iso.slice(0, 7) !== month) month = iso.slice(0, 7);
	}
	function pick(iso: string) {
		const p = M.periodPick(from, to, iso);
		onchange(p.from, p.to);
		cursor = iso;
	}
	function typed(which: 'from' | 'to') {
		const s = which === 'from' ? fromText : toText;
		const iso = s.trim() ? M.parseDay(s, today) : '';
		if (s.trim() && !iso) return;
		let f = which === 'from' ? iso : from;
		let t = which === 'to' ? iso : to;
		if (f && t && f > t) [f, t] = [t, f];
		onchange(f, t);
		if (iso) setCursor(iso);
	}
	const KEYS: Record<string, string> = { ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down', PageUp: 'pageup', PageDown: 'pagedown', Home: 'home', End: 'end' };
	let gridEl = $state<HTMLElement>();
	function key(e: KeyboardEvent) {
		const k = KEYS[e.key];
		if (k) setCursor(M.calendarMove(cursor, k));
		else if (e.key === 't' || e.key === 'T') setCursor(today);
		else if (e.key === 'Enter' || e.key === ' ') pick(cursor);
		else if (e.key === 'Delete' || e.key === 'Backspace') onchange('', '');
		else return;
		e.preventDefault();
		e.stopPropagation();
		queueMicrotask(() => (gridEl?.querySelector('[data-cursor="1"]') as HTMLElement | null)?.focus());
	}
	let wheelAcc = 0;
	function wheel(e: WheelEvent) {
		e.preventDefault();
		wheelAcc += e.deltaY;
		if (Math.abs(wheelAcc) < 60) return;
		month = M.shiftMonth(month, wheelAcc > 0 ? 1 : -1);
		wheelAcc = 0;
	}
	const status = $derived(from && !to ? 'Now pick the last day' : from || to ? M.periodLabel(from, to) : 'Pick the first day');
</script>

<div class="rc" onwheel={wheel}>
	{#if quick.length}
		<div class="quick" role="group" aria-label="Quick periods">
			{#each quick as [name, a, b] (name)}<button type="button" class="act" class:on={from === a && to === b} aria-pressed={from === a && to === b} onclick={() => { onchange(a, b); ondone?.(); }}>{name}</button>{/each}
		</div>
	{/if}
	<div class="typed">
		<label><span>From</span><input
			bind:value={fromText}
			class:bad={bad(fromText)}
			placeholder="12 Nov"
			autocomplete="off"
			onfocus={() => (fromFocus = true)}
			onblur={() => { fromFocus = false; typed('from'); }}
			onkeydown={(e) => { if (e.key === 'Enter') { e.preventDefault(); typed('from'); } }} /></label>
		<label><span>To</span><input
			bind:value={toText}
			class:bad={bad(toText)}
			placeholder="16 Nov"
			autocomplete="off"
			onfocus={() => (toFocus = true)}
			onblur={() => { toFocus = false; typed('to'); }}
			onkeydown={(e) => { if (e.key === 'Enter') { e.preventDefault(); typed('to'); } }} /></label>
	</div>
	<div class="head">
		<button type="button" class="nav" aria-label="Earlier month" title="Earlier month (PageUp, wheel)" onclick={() => (month = M.shiftMonth(month, -1))}><Icon name="left" size={16} /></button>
		<b>{M.monthLabel(month)}</b>
		<button type="button" class="nav" aria-label="Later month" title="Later month (PageDown, wheel)" onclick={() => (month = M.shiftMonth(month, 1))}><Icon name="right" size={16} /></button>
	</div>
	<!-- svelte-ignore a11y_interactive_supports_focus -->
	{#key month}
	<div
		class="grid"
		in:rise={{ x: monthDir * 14, y: 0, duration: 220 }}
		role="grid"
		aria-label="Pick the first and the last day"
		bind:this={gridEl}
		onkeydown={key}
		onfocusin={() => (gridFocused = true)}
		onfocusout={() => (gridFocused = false)}
		onpointerleave={() => (hover = '')}
	>
		{#each ['M', 'T', 'W', 'T', 'F', 'S', 'S'] as d, i (i)}<span class="dow" aria-hidden="true">{d}</span>{/each}
		{#each cells as c (c.iso)}
			{@const edge = c.iso === from || c.iso === to}
			{@const inside = !!(lo && hi) && c.iso > lo && c.iso < hi}
			<button
				type="button"
				role="gridcell"
				class="day"
				class:out={!c.inMonth}
				class:edge
				class:inside
				class:preview={inside && !to}
				class:today={c.iso === today}
				aria-selected={edge || inside}
				aria-label={M.formatDate(c.iso)}
				tabindex={c.iso === cursor ? 0 : -1}
				data-cursor={c.iso === cursor ? '1' : undefined}
				onpointerenter={() => (hover = c.iso)}
				onclick={() => pick(c.iso)}
				ondblclick={() => { onchange(c.iso, c.iso); cursor = c.iso; }}
			>{c.day}</button>
		{/each}
	</div>
	{/key}
	<div class="foot">
		<span>{status}</span>
		<span class="sp"></span>
		{#if from || to}<button type="button" class="act" title="Delete" onclick={() => onchange('', '')}>Clear</button>{/if}
		{#if ondone}<button type="button" class="act on" title="Esc" onclick={ondone}>Done</button>{/if}
	</div>
</div>

<style>
	.rc { display: grid; gap: 8px; width: 100%; max-width: 340px; }
	.typed { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
	.typed label { display: grid; gap: 4px; font-size: 12px; color: var(--dim-2); }
	.typed input { height: 36px; padding: 0 10px; border: 0; border-radius: var(--r-md); background: var(--surface); color: var(--fg); font: inherit; font-size: 13px; min-width: 0; }
	.typed input:focus { outline: none; box-shadow: 0 0 0 2px var(--focus); }
	.typed input.bad { box-shadow: 0 0 0 2px var(--debit); }
	.head { display: flex; align-items: center; justify-content: space-between; }
	.head b { font-size: 13px; }
	.nav { display: grid; place-items: center; width: 32px; height: 32px; border: 0; border-radius: var(--r-md); background: none; color: var(--dim-1); cursor: pointer; }
	@media (pointer: coarse) { .nav { width: 44px; height: 44px; } }
	@media (hover: hover) { .nav:hover { background: var(--fill-hover); color: var(--fg); } }
	.grid { display: grid; grid-template-columns: repeat(7, 1fr); gap: 2px; }
	.dow { text-align: center; font-size: 11px; color: var(--dim-3); padding: 2px 0; }
	.day { transition: background-color 120ms var(--ease-out), color 120ms var(--ease-out), border-radius 120ms; height: 34px; border: 0; border-radius: var(--r-sm); background: none; color: var(--fg); font: inherit; font-size: 13px; font-variant-numeric: tabular-nums; cursor: pointer; }
	@media (hover: hover) { .day:hover { background: var(--fill-hover); } }
	.day.out { color: var(--dim-3); }
	.day.today { font-weight: 700; text-decoration: underline; }
	.day.inside { background: color-mix(in srgb, var(--accent) 18%, transparent); border-radius: 0; }
	.day.preview { background: color-mix(in srgb, var(--accent) 10%, transparent); }
	.day.edge { background: var(--accent-container); color: var(--accent-text); font-weight: 700; }
	.day:focus-visible { outline: 2px solid var(--focus); outline-offset: -2px; }
	.foot { display: flex; align-items: center; gap: 8px; font-size: 12px; color: var(--dim-2); }
	.quick { display: flex; flex-wrap: wrap; gap: 8px; }
	.sp { flex: 1; }
	.act { height: 30px; padding: 0 12px; border: 0; border-radius: var(--r-md); background: var(--chip); color: var(--fg); font: inherit; font-size: 12px; font-weight: 600; cursor: pointer; }
	.act.on { background: var(--accent-container); color: var(--accent-text); }
	@media (pointer: coarse) { .act { min-height: 44px; } }
	@media (max-width: 899px) {
		.rc { max-width: none; }
		.day { height: 44px; font-size: 14px; }
		.typed input { height: 42px; font-size: 14px; }
	}
</style>
