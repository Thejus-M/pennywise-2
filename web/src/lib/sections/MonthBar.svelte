<script lang="ts">
	// The months in one line, as in Cashew: older ones to the left, the chosen one in the middle with
	// its line under it, the coming month to the right. One tap shows that month.
	import { tick, untrack } from 'svelte';
	import { store, M } from '#lib/store.svelte.ts';
	import { reduced } from '#lib/motion.ts';
	import Icon from '#lib/ui/Icon.svelte';
	let { onpick }: { onpick?: () => void } = $props();
	const NAMES = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
	const now = $derived(store.today.slice(0, 7));
	const months = $derived.by(() => {
		const b = store.filterBounds;
		// One month more than now, or up to the last known payment.
		const next = M.shiftMonth(now, 1);
		const last = b?.lastMonth > next ? b.lastMonth : next;
		const first = b?.firstMonth && b.firstMonth < now ? b.firstMonth : now;
		const out: string[] = [];
		for (let m = first; m <= last && out.length < 600; m = M.shiftMonth(m, 1)) out.push(m);
		return out;
	});
	const picked = $derived(/^\d{4}-\d{2}$/.test(store.filter.month ?? '') ? store.filter.month : '');
	let strip = $state<HTMLElement>();
	/** Which way this month is when it is out of sight. */
	let away = $state<'' | 'left' | 'right'>('');
	let before = '';
	const place = (m: string, smooth: boolean) => {
		const el = strip?.querySelector<HTMLElement>(`[data-m="${m}"]`);
		if (el && strip) strip.scrollTo({ left: el.offsetLeft - (strip.clientWidth - el.offsetWidth) / 2, behavior: smooth && !reduced() ? 'smooth' : 'auto' });
	};
	// The chosen month moves to the middle. Older months that load later must not push it away.
	$effect(() => {
		const m = picked || now;
		void months.length;
		untrack(async () => {
			await tick();
			place(m, !!before && before !== m);
			before = m;
			look();
		});
	});
	function look() {
		const el = strip?.querySelector<HTMLElement>(`[data-m="${now}"]`);
		if (!el || !strip) return;
		const x = el.offsetLeft - strip.scrollLeft;
		away = x + el.offsetWidth < 8 ? 'left' : x > strip.clientWidth - 8 ? 'right' : '';
	}
	const pick = (m: string) => {
		store.pickMonth(m);
		onpick?.();
	};
	/** The strip has no width while its page is hidden, and gets another one when the phone turns. */
	const sized = (el: HTMLElement) => {
		if (typeof ResizeObserver === 'undefined') return;
		const o = new ResizeObserver(() => { place(picked || now, false); look(); });
		o.observe(el);
		return () => o.disconnect();
	};
</script>

<div class="bar">
	<div class="months" bind:this={strip} role="group" aria-label="Month" onscroll={look} {@attach (el) => untrack(() => sized(el))}>
		{#each months as m (m)}
			<button type="button" data-m={m} class:now={m === now} class:later={m > now} aria-pressed={picked === m} aria-label={M.monthLabel(m)} onclick={() => pick(m)}>
				<span>{NAMES[Number(m.slice(5)) - 1]}</span>{#if m.slice(0, 4) !== now.slice(0, 4)}<small>{m.slice(0, 4)}</small>{/if}
			</button>
		{/each}
	</div>
	{#if away}<button type="button" class="back {away}" aria-label="Back to this month" title="Back to this month" onclick={() => pick(now)}><Icon name={away} size={18} /></button>{/if}
</div>

<style>
	.bar { position: relative; min-width: 0; }
	/* 100px for a month, and three in sight on the smallest phone. The room at both ends lets the first and
	   the last month stand in the middle too. */
	.months { --w: clamp(84px, 26%, 100px); position: relative; display: flex; min-width: 0; overflow-x: auto; scrollbar-width: none; overscroll-behavior-x: contain; box-shadow: inset 0 -2px 0 var(--fill-normal); }
	.months::before, .months::after { content: ''; flex: none; width: calc(50% - var(--w) / 2); }
	.months::-webkit-scrollbar { display: none; }
	.months button { position: relative; flex: none; display: grid; align-content: center; justify-items: center; width: var(--w); height: 44px; border-radius: var(--r-md) var(--r-md) 0 0; color: var(--dim-2); font-size: 13.5px; line-height: 1.15; transition: color 200ms var(--ease); }
	.months button.now { font-weight: 700; }
	.months button.later { color: var(--dim-3, var(--dim-2)); }
	small { font-size: 10.5px; font-weight: 500; }
	.months button::after { content: ''; position: absolute; left: 0; right: 0; bottom: 0; height: 3px; border-radius: 4px 4px 0 0; background: var(--accent); scale: 0 1; opacity: 0; transition: scale 260ms var(--ease-out), opacity 160ms linear; }
	.months button.now::after { left: 14%; right: 14%; scale: 1; opacity: 0.35; }
	.months button[aria-pressed='true'] { color: var(--fg); font-weight: 700; }
	.months button[aria-pressed='true']::after { left: 0; right: 0; scale: 1; opacity: 1; }
	.months button:active { background: var(--fill-pressed); }
	.back { position: absolute; top: 0; display: grid; place-items: center; width: 44px; height: 41px; border-radius: var(--r-md); background: var(--accent-container); color: var(--accent-text); }
	.back.left { left: 0; }
	.back.right { right: 0; }
	@media (hover: hover) { .months button:hover:not([aria-pressed='true']) { background: var(--fill-hover); } }
	@media (prefers-reduced-motion: reduce) { .months button::after { transition: none; } }
</style>
