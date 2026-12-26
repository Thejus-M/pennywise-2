<script lang="ts">
	// The photo that the model reads now, on every page: closed one line, open the steps and the model's
	// own words as they come. It looks and works like FetchDock, and stands on top of it.
	import { onDestroy } from 'svelte';
	import { slide } from 'svelte/transition';
	import Icon from '#lib/ui/Icon.svelte';
	import { quintOut, press, reduced, rise } from '#lib/motion.ts';
	import { LiveBill } from '#lib/receipts/live-bill.svelte.ts';
	import ReadStatus from '#lib/receipts/ReadStatus.svelte';
	import { store, M } from '#lib/store.svelte.ts';
	import { STEPS } from '#lib/receipts/read-status.ts';

	/** The oldest first: the reader takes them in that order. */
	const ids = $derived<string[]>(store.receipts.filter((r: any) => r.scanning).map((r: any) => r.id).reverse());
	const key = $derived(ids.join());
	let open = $state(true);
	/** Closed for these photos; a new photo opens it again. */
	let shut = $state<string[]>([]);
	let id = $state('');
	let ended = $state('');
	let looked = 0;
	const it = new LiveBill(() => id);
	// Follow the photo that is read now. One that only waits: look at the next, once around.
	$effect(() => {
		void key;
		looked = 0;
	});
	$effect(() => {
		if (!ids.length) {
			if (id) [ended, id] = [id, ''];
			return;
		}
		ended = '';
		if (!ids.includes(id)) id = ids[0];
		else if (it.live?.stage === 'waiting' && ids.length > 1 && looked < ids.length) {
			looked++;
			id = ids[(ids.indexOf(id) + 1) % ids.length];
		}
	});
	const done = $derived(ended ? store.receipts.find((r: any) => r.id === ended) : null);
	const shown = $derived(ids.length ? ids.some((i) => !shut.includes(i)) : !!done && !shut.includes(ended));
	const pic = $derived(id || ended);
	const w = $derived(it.words);
	const head = $derived(id ? (it.lost ? 'The server does not answer' : (w?.head ?? 'Reading the photo')) : done?.error ? 'The photo could not be read' : 'The bill is read');
	const sub = $derived(
		id ? [w?.facts.slice(-3).join(' · '), ids.length > 1 ? `${ids.length - 1} more` : ''].filter(Boolean).join(' · ')
		: done ? [done.merchant, done.total != null ? '₹' + M.formatGrouped(Math.abs(Number(done.total))) : ''].filter(Boolean).join(' · ') : ''
	);
	let leave: ReturnType<typeof setTimeout> | undefined;
	$effect(() => {
		clearTimeout(leave);
		if (ended) leave = setTimeout(() => (ended = ''), 10_000);
	});
	onDestroy(() => clearTimeout(leave));
	function room(node: HTMLElement) {
		const el = document.documentElement;
		const ro = new ResizeObserver(() => {
			el.style.setProperty('--dock-b', Math.min(node.offsetHeight, 72) + 8 + 'px');
			el.style.setProperty('--dock-all-b', node.offsetHeight + 8 + 'px');
		});
		ro.observe(node);
		return { destroy: () => (ro.disconnect(), el.style.removeProperty('--dock-b'), el.style.removeProperty('--dock-all-b')) };
	}
</script>

{#if shown}
	<section class="dock" class:wide={store.wide} aria-label="Reading a bill" use:room transition:rise={{ y: 24, scale: 0.98, duration: 280 }}>
		<div class="top">
			<button type="button" class="pic" aria-label="Open the photo" onclick={() => store.openViewer(pic)} use:press><img src={store.smallPhotoUrl(pic)} alt="" /></button>
			{#if id}
				<button type="button" class="sum" aria-expanded={open} onclick={() => (open = !open)} use:press>
					<span class="tt"><b>{open ? 'Reading a bill' : head}</b><span class="sub num">{open ? (ids.length > 1 ? `${ids.length - 1} more wait` : 'You can go on. It works alone.') : sub}</span></span>
					<span class="chev" class:up={!open}><Icon name="down" size={18} /></span>
				</button>
			{:else}
				<button type="button" class="sum" onclick={() => (store.openViewer(ended), (ended = ''))} use:press>
					<span class="tt"><b role="status">{head}</b>{#if sub}<span class="sub num">{sub}</span>{/if}</span><span class="go">Open</span>
				</button>
			{/if}
			<button type="button" class="x" aria-label="Close" onclick={() => (id ? (shut = [...ids]) : (ended = ''))} use:press><Icon name="close" size={16} /></button>
		</div>
		{#if open && id}
			<div class="open" transition:slide={{ duration: reduced() ? 0 : 260, easing: quintOut }}>
				{#key id}<ReadStatus {id} watch={it} lines />{/key}
			</div>
		{/if}
		{#if id}<span class="bar" aria-hidden="true"><i style="transform: scaleX({((w?.at ?? 0) + 0.5) / STEPS.length})"></i></span>{/if}
	</section>
{/if}

<style>
	.dock {
		position: fixed; z-index: var(--z-dock); left: 8px; right: 8px; bottom: calc(var(--tabbar-h, 65px) + var(--dock-all-a, 0px) + 8px);
		display: flex; flex-direction: column; overflow: hidden; max-height: min(calc(100dvh - var(--tabbar-h, 65px) - var(--dock-all-a, 0px) - 80px), 520px); min-height: 64px;
		border: 1px solid var(--border-normal); border-radius: var(--r-xl); background: var(--raised); color: var(--fg); box-shadow: var(--elev);
	}
	.dock.wide { left: auto; right: 24px; bottom: calc(var(--dock-all-a, 0px) + 24px); width: 420px; }
	.top { display: flex; align-items: center; flex: none; padding-left: 10px; }
	.pic { flex: none; width: 40px; height: 48px; overflow: hidden; border-radius: var(--r-sm); background: var(--sunken); }
	.pic img { display: block; width: 100%; height: 100%; object-fit: cover; object-position: top; }
	.sum { display: flex; align-items: center; gap: 12px; flex: 1; min-width: 0; min-height: 60px; padding: 8px 4px 8px 12px; text-align: left; }
	.tt { display: grid; flex: 1; min-width: 0; gap: 1px; }
	.tt b { font-size: 15px; line-height: 1.3; }
	.sub { overflow: hidden; color: var(--dim-2); font-size: 13px; line-height: 1.35; text-overflow: ellipsis; white-space: nowrap; }
	.go { color: var(--accent-text); font-size: 14px; font-weight: 600; }
	.chev { flex: none; display: grid; color: var(--dim-2); transition: rotate 200ms var(--ease-out); }
	.chev.up { rotate: 180deg; }
	.x { flex: none; display: grid; place-items: center; width: 44px; height: 44px; margin-right: 6px; border-radius: var(--r-md); color: var(--dim-2); }
	.open { overflow-y: auto; overscroll-behavior: contain; scrollbar-width: thin; padding: 4px 14px 14px; }
	.bar { flex: none; height: 3px; background: var(--chip-hover); }
	.bar i { display: block; height: 100%; background: var(--accent); transform-origin: left; transition: transform 500ms var(--ease-out); }
	@media (prefers-reduced-motion: reduce) { .bar i, .chev { transition: none; } }
</style>
