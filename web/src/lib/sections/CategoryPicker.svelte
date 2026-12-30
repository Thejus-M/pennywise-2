<script lang="ts">
	// The one category picker: search, the likely ones (when it knows the payment), then every group as a
	// tile and its parts one step in. The groups for the other direction wait under "Other categories".
	import { untrack } from 'svelte';
	import CatIcon from '#lib/ui/CatIcon.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import { store, M } from '#lib/store.svelte.ts';
	import { popIn, rise, staggerDelay } from '#lib/motion.ts';
	import { choiceText, findCategories, likely, type Choice } from '#lib/likely.ts';

	let {
		amount,
		current = '',
		sub: currentSub = '',
		txn = null,
		focus = false,
		onlyThis = $bindable(false),
		scope = false,
		onpick,
		onclose
	}: {
		amount: number;
		current?: string;
		sub?: string;
		/** The payment, for the likely ones. */
		txn?: any;
		/** What takes the focus on a PC: the search, or the first likely one. On a phone nothing: the keyboard would cover the tiles. */
		focus?: 'field' | 'first' | false;
		onlyThis?: boolean;
		/** Shows "All 11 from Swiggy". */
		scope?: boolean;
		onpick: (cat: string, sub: string) => void;
		/** Esc, when there is nothing left to step back from. */
		onclose?: () => void;
	} = $props();

	const kind = $derived(amount < 0 ? 'expense' : 'income');
	const own = (c: any) => c.type === kind || c.type === 'balance' || (c.type !== 'income' && c.type !== 'expense');
	const list = $derived(store.categories.filter(own));
	const others = $derived(store.categories.filter((c: any) => !own(c)));
	const of = (name: string) => store.categories.find((c: any) => c.name === name);
	const icon = (c: any) => M.categoryIcon(c.name, store.categories);
	const subIcon = (c: any, s: string) => M.subcategoryIcon(c.name, s, store.categories) || icon(c);
	let main = $state<any>(null);
	let more = $state(untrack(() => others.some((c: any) => c.name === current)));

	let q = $state('');
	let at = $state(0);
	const hits = $derived(findCategories(q, [...list, ...others]).slice(0, 12));
	const best = $derived(txn ? likely(txn, store.transactions, store.categories) : []);
	const isNow = (c: Choice) => c.category === current && c.sub === currentSub;
	const from = $derived(txn && scope ? store.countOf(txn.groupKey) : 1);
	const uid = `cp-${Math.random().toString(36).slice(2, 8)}`;

	let root = $state<HTMLElement>();
	let field = $state<HTMLInputElement>();
	$effect(() => {
		if (focus) untrack(() => ((focus === 'first' && root?.querySelector<HTMLElement>('.choice')) || field)?.focus({ preventScroll: true }));
	});
	// A new one, named by what was typed: at the top, or under the group that is open.
	let making = $state(false);
	let subName = $state('');
	let naming = $state(false);
	async function make(name: string, parent: string) {
		making = true;
		const ok = await store.newCategory(name, parent, amount > 0);
		making = false;
		if (ok) onpick(parent || name.trim(), parent ? name.trim() : '');
	}
	const asking = $derived(!!(txn && store.aiAsking?.[txn.id]));
	function open(c: any) {
		if (!c.subcategories?.length) return onpick(c.name, '');
		main = c;
		q = '';
		queueMicrotask(() => root?.querySelector<HTMLElement>('.sub-head button')?.focus({ preventScroll: true }));
	}
	function back() {
		main = null;
		queueMicrotask(() => field?.focus({ preventScroll: true }));
	}
	function key(e: KeyboardEvent) {
		if (e.ctrlKey || e.metaKey || e.altKey) return;
		const inField = e.target === field;
		if (e.key === 'Escape') {
			if (q) q = '';
			else if (main) back();
			else if (onclose) onclose();
			else return;
		} else if (!q && !main && /^[1-6]$/.test(e.key) && best[+e.key - 1]) onpick(best[+e.key - 1].category, best[+e.key - 1].sub);
		else if (inField && q && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) at = (at + (e.key === 'ArrowDown' ? 1 : -1) + hits.length) % Math.max(1, hits.length);
		else if (inField && e.key === 'Enter') {
			if (hits[at]) onpick(hits[at].category, hits[at].sub);
		} else {
			// What is typed in the search is no key of the page behind.
			if (inField && e.key !== 'Tab') e.stopPropagation();
			return;
		}
		e.preventDefault();
		e.stopPropagation();
	}
</script>

{#snippet mark(c: Choice, size = 18)}
	{@const g = of(c.category)}
	<span class="ico" style="--c: {g?.color || 'var(--accent)'}"><CatIcon glyph={g ? (c.sub ? subIcon(g, c.sub) : icon(g)) : ''} {size} /></span>
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="picker" bind:this={root} onkeydown={key}>
	{#if !main}
		<label class="find">
			<Icon name="search" size={16} />
			<input bind:this={field} bind:value={q} data-late={focus ? undefined : ''} oninput={() => (at = 0)} type="text" enterkeyhint="done" placeholder="Find a category" aria-label="Find a category" autocomplete="off" role="combobox" aria-expanded={!!q} aria-controls="{uid}-hits" aria-activedescendant={q && hits.length ? `${uid}-${at}` : undefined} />
		</label>
	{/if}
	{#if q}
		{#if hits.length}
			<ul class="hits" id="{uid}-hits" role="listbox" aria-label="Categories">
				{#each hits as h, i (choiceText(h))}
					<!-- svelte-ignore a11y_click_events_have_key_events -->
					<li id="{uid}-{i}" role="option" aria-selected={i === at} class:at={i === at} onpointermove={() => (at = i)} onclick={() => onpick(h.category, h.sub)}>
						{@render mark(h)}<span class="w">{choiceText(h)}</span>{#if isNow(h)}<Icon name="check" size={16} />{/if}
					</li>
				{/each}
			</ul>
		{:else}<p class="none">No category called “{q.trim()}”.</p>{/if}
		{#if q.trim().length <= 40 && !hits.some((h) => !h.sub && h.category.toLowerCase() === q.trim().toLowerCase())}
			<button type="button" class="make" disabled={making || store.offline} onclick={() => make(q, '')}><Icon name="plus" size={16} /> New category “{q.trim()}”</button>
		{/if}
	{:else if !main}
		<div class="acts">
			<button type="button" class="make" disabled={store.offline} onclick={() => { naming = true; queueMicrotask(() => field?.focus()); }}><Icon name="plus" size={16} /> New category</button>
			{#if txn && !txn.ai}<button type="button" class="make ai" disabled={asking || store.offline} onclick={() => store.askAi([txn.id])}><Icon name="sparkle" size={15} /> {asking ? 'The AI is looking…' : 'Ask the AI'}</button>{/if}
		</div>
		{#if naming}<p class="none">Type its name in the box above.</p>{/if}
		{#if best.length}
			<span class="lbl">Likely</span>
			<div class="best">
				{#each best as b, i (`${choiceText(b)}:${i}`)}
					<button type="button" class="choice" class:now={isNow(b)} aria-current={isNow(b) || undefined} title={b.why === 'ai' ? 'The AI suggests it' : b.why === 'payee' ? 'This payee had it last' : undefined} onclick={() => onpick(b.category, b.sub)}>
						{@render mark(b, 16)}<span class="w">{b.sub || b.category}{#if b.sub}<small>{b.category}</small>{/if}</span>
						{#if isNow(b)}<Icon name="check" size={14} />{:else if b.why === 'ai'}<Icon name="sparkle" size={13} />{:else if focus}<kbd>{i + 1}</kbd>{/if}
					</button>
				{/each}
			</div>
			<span class="lbl">All</span>
		{/if}
		{#snippet tiles(cs: any[])}
			<div class="grid">
				{#each cs as c, i (c.id ?? `${c.name}:${i}`)}
					<button type="button" in:popIn={{ delay: staggerDelay(i, 14, 12), duration: 200, scale: 0.94 }} class="tile" class:current={c.name === current} aria-current={c.name === current || undefined} onclick={() => open(c)}>
						<span class="ring ico" style="--c: {c.color || 'var(--accent)'}"><CatIcon glyph={icon(c)} size={20} />{#if c.name === current}<span class="tick"><Icon name="check" size={11} /></span>{/if}</span>
						<span class="name" lang="en">{c.name}</span>
					</button>
				{/each}
			</div>
		{/snippet}
		{@render tiles(list)}
		{#if others.length}
			<button type="button" class="more" aria-expanded={more} onclick={() => (more = !more)}>Other categories <Icon name={more ? 'up' : 'down'} size={14} /></button>
			{#if more}{@render tiles(others)}{/if}
		{/if}
	{:else}
		<div class="sub-head">
			<button type="button" class="link" onclick={back}><Icon name="left" size={14} /> Back</button>
			<button type="button" class="link" onclick={() => onpick(main.name, '')}>{main.name}, no part{#if current === main.name && !currentSub} <Icon name="check" size={14} />{/if}</button>
		</div>
		<div class="grid three" in:rise={{ x: 14, y: 0, duration: 220 }}>
			{#each main.subcategories as s, j (`${s}:${j}`)}
				{@const now = current === main.name && s === currentSub}
				<button type="button" class="tile" class:current={now} aria-current={now || undefined} onclick={() => onpick(main.name, s)}>
					<span class="ring ico" style="--c: {main.color || 'var(--accent)'}"><CatIcon glyph={subIcon(main, s)} size={20} />{#if now}<span class="tick"><Icon name="check" size={11} /></span>{/if}</span>
					<span class="name" lang="en">{s}</span>
				</button>
			{/each}
		</div>
		<form class="newsub" onsubmit={(e) => { e.preventDefault(); if (subName.trim()) void make(subName, main.name); }}>
			<input bind:value={subName} maxlength="40" placeholder="New subcategory of {main.name}" aria-label="New subcategory of {main.name}" autocomplete="off" />
			<button type="submit" class="make" disabled={making || !subName.trim() || store.offline}><Icon name="plus" size={16} /> Add</button>
		</form>
	{/if}
	{#if scope && from > 1}
		<label class="scope"><input type="checkbox" checked={!onlyThis} onchange={(e) => (onlyThis = !e.currentTarget.checked)} /> All {from} from {M.transactionDisplayName(txn, store.merchantNames)}</label>
	{/if}
</div>

<style>
	.acts { display: flex; gap: 8px; margin: 6px 0; }
	.acts .make { flex: 1 1 0; min-width: 0; margin: 0; justify-content: center; }
	.newsub { display: flex; gap: 8px; margin-top: 10px; }
	.newsub input { flex: 1; min-width: 0; min-height: 44px; padding: 0 12px; border: 1px solid var(--border-normal); border-radius: var(--r-md); background: var(--surface); color: var(--fg); font: inherit; font-size: 16px; }
	.newsub .make { width: auto; margin: 0; flex: none; }
	.make { display: flex; align-items: center; gap: 8px; width: 100%; min-height: 44px; margin: 6px 0; padding: 0 12px; border: 1px dashed var(--border-normal); border-radius: var(--r-md); background: none; color: var(--accent-text); font: inherit; font-size: 14px; font-weight: 600; cursor: pointer; text-align: left; }
	.make:disabled { opacity: 0.6; cursor: default; }
	.make.ai { border-style: solid; border-color: transparent; background: var(--accent-container); }
	.picker { align-content: start; display: grid; grid-template-columns: minmax(0, 1fr); gap: 8px; container-type: inline-size; }
	.find { display: flex; align-items: center; gap: 8px; height: 40px; padding: 0 12px; border-radius: var(--r-md); background: var(--chip); color: var(--dim-2); }
	.find:focus-within { outline: 2px solid var(--focus); outline-offset: 0; }
	.find input { flex: 1; min-width: 0; height: 100%; border: 0; padding: 0; background: none; color: var(--fg); font: inherit; font-size: 14px; outline: none; }
	.find input::placeholder { color: var(--dim-2); }
	.lbl { font-size: 12px; font-weight: 700; color: var(--dim-2); }
	.ico { --mix: color-mix(in srgb, var(--c) 70%, var(--fg)); flex: none; display: grid; place-items: center; color: var(--mix); }
	.best { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 6px; }
	.choice { display: flex; align-items: center; gap: 8px; min-width: 0; min-height: 44px; padding: 4px 10px; border-radius: var(--r-md); background: var(--chip); font-size: 13px; font-weight: 600; text-align: left; }
	@media (hover: hover) { .choice:hover { background: var(--chip-hover); } }
	.choice.now { background: var(--accent-container); color: var(--accent-text); }
	.w { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.w small { display: block; overflow: hidden; text-overflow: ellipsis; color: var(--dim-2); font-size: 11px; font-weight: 500; }
	kbd { color: var(--dim-2); font: inherit; font-size: 11px; }
	.grid { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 4px; }
	.grid.three { grid-template-columns: repeat(3, minmax(0, 1fr)); }
	@container (max-width: 300px) { .grid { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
	@container (min-width: 620px) { .grid, .grid.three { grid-template-columns: repeat(6, minmax(0, 1fr)); } .best { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
	.tile { display: grid; justify-items: center; align-content: start; gap: 4px; min-width: 0; padding: 8px 2px; border-radius: var(--r-md); transition: background-color 100ms var(--ease); }
	@media (hover: hover) { .tile:hover { background: var(--fill-hover); } }
	.tile.current { background: var(--fill-selected); }
	.ring { position: relative; width: 40px; height: 40px; border-radius: 50%; border: 1.5px solid color-mix(in srgb, var(--c) 85%, transparent); }
	.tick { position: absolute; right: -4px; bottom: -4px; display: grid; place-items: center; width: 17px; height: 17px; border-radius: 50%; background: var(--accent); color: var(--on-accent); }
	.name { max-width: 100%; text-align: center; font-size: 12px; line-height: 1.2; hyphens: auto; overflow-wrap: break-word; }
	.more, .link { display: inline-flex; align-items: center; gap: 6px; justify-self: start; min-height: 36px; padding: 0 6px; border-radius: var(--r-sm); color: var(--accent-text); font-size: 13px; font-weight: 700; text-align: left; }
	@media (hover: hover) { .more:hover, .link:hover { background: var(--fill-hover); } }
	.sub-head { display: flex; justify-content: space-between; gap: 8px; }
	.hits { list-style: none; margin: 0; padding: 0; }
	.hits li { display: flex; align-items: center; gap: 10px; min-height: 40px; padding: 0 10px; border-radius: var(--r-md); font-size: 14px; cursor: pointer; }
	.hits li.at { background: var(--fill-hover); }
	.none { margin: 4px 0; color: var(--dim-2); font-size: 14px; }
	.scope { position: sticky; bottom: 0; display: flex; align-items: center; gap: 8px; min-height: 40px; padding: 0 4px; background: var(--picker-bg, var(--surface)); border-top: 1px solid var(--sep); font-size: 13px; font-weight: 600; overflow-wrap: anywhere; }
	.scope input { width: 18px; height: 18px; flex: none; accent-color: var(--accent); }
	@media (pointer: coarse) {
		.find { height: 44px; }
		.find input { font-size: 16px; }
		.more, .link, .hits li, .scope { min-height: 44px; }
	}
</style>
