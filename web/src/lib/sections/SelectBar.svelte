<script lang="ts">
	// "Select many": what is ticked and what to do with it. It stands over the tab bar on a phone and at the
	// bottom of the list on a PC, so the list does not move. One action is one change with one Undo.
	import Button from '#lib/ui/Button.svelte';
	import IconBtn from '#lib/ui/IconBtn.svelte';
	import Menu, { type MenuItem } from '#lib/ui/Menu.svelte';
	import Sheet from '#lib/ui/Sheet.svelte';
	import CategoryPicker from './CategoryPicker.svelte';
	import { store, M } from '#lib/store.svelte.ts';
	import { rise } from '#lib/motion.ts';

	let { all: whole = true }: { /** False where only a part of the list shows: no "Tick all". */ all?: boolean } = $props();
	const ids = $derived(store.selectedIds);
	const picked = $derived(store.transactions.filter((t: any) => ids.includes(t.id)));
	const sum = $derived(picked.reduce((s: number, t: any) => s + t.amount, 0));
	const all = $derived(store.rows.filter((r: any) => !r.isTransfer).length);
	let picking = $state(false);
	let tripping = $state(false);
	const what = $derived(ids.length === 1 ? '1 payment changes' : `${ids.length} payments change`);
	async function addToTrip(trip: string) {
		tripping = false;
		const out = picked.filter((t: any) => t.amount < 0);
		let n = 0;
		for (const t of out) if (await store.addToTrip(trip, t.id)) n++;
		if (n) store.toast(`${n} ${n === 1 ? 'payment is' : 'payments are'} in the trip.`, 'credit');
		if (n === out.length) store.selected = {};
	}
	const more = $derived<MenuItem[]>([
		...(store.cashewTracks ? [] : [{ icon: 'undo' as const, label: 'Not reviewed', disabled: !ids.length || store.offline, run: () => void store.reviewMany(ids, false) }]),
		...(store.snap?.ai?.ready ? [{ icon: 'sparkle' as const, label: 'Ask AI', disabled: !ids.length || store.offline, run: () => { void store.askAi(ids); store.selected = {}; } }] : []),
		...(store.trips.length ? [{ icon: 'plane' as const, label: 'Add to a trip', disabled: !picked.some((t: any) => t.amount < 0) || store.offline, run: () => (tripping = true) }] : []),
		...(whole ? [{ icon: 'check' as const, label: `Tick all ${all}`, run: () => store.tickAll() }] : [])
	]);
	function keys(e: KeyboardEvent) {
		const el = e.target as HTMLElement;
		if (picking || tripping || e.defaultPrevented || el.closest('input, textarea, select, [role=dialog], [role=menu]')) return;
		if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'a') { if (whole) store.tickAll(); }
		else if (e.ctrlKey || e.metaKey || e.altKey) return;
		else if (e.key === 'Escape') store.endSelect();
		else if (e.key.toLowerCase() === 'c' && ids.length) picking = true;
		else if (e.key.toLowerCase() === 'r' && ids.length && !store.cashewTracks) void store.reviewMany(ids, true);
		else return;
		e.preventDefault();
		e.stopPropagation();
	}
</script>

<svelte:window onkeydowncapture={store.selectionMode ? keys : undefined} />

{#if store.selectionMode}
	<div class="bar" role="toolbar" aria-label="Ticked payments" transition:rise={{ y: 10, duration: 200 }}>
		<IconBtn icon="close" label="Done" tip="top" onclick={() => store.endSelect()} />
		<span class="what" role="status"><b>{ids.length} ticked</b>{#if ids.length}<span class="num">{sum < 0 ? '-' : sum > 0 ? '+' : ''}₹{M.formatGrouped(Math.abs(sum))}</span>{/if}</span>
		<span class="acts">
			<Button kind="tonal" title="C" disabled={!ids.length || store.offline} onclick={() => (picking = true)}>Category</Button>
			{#if !store.cashewTracks}<Button title="R" disabled={!ids.length || store.offline} onclick={() => void store.reviewMany(ids, true)}>Reviewed</Button>{/if}
			<Menu items={more} up />
		</span>
	</div>
{/if}
{#if picking}
	<Sheet title="Category" sub="{what}. Other payments from the same payees stay as they are." onclose={() => (picking = false)}>
		<div class="tall"><CategoryPicker amount={sum || -1} focus={store.wide ? 'field' : false} onclose={() => (picking = false)} onpick={(c, s) => { picking = false; void store.categoriseMany(ids, c, s); }} /></div>
	</Sheet>
{/if}
{#if tripping}
	<Sheet title="Add to a trip" sub="Only the money out of the ticked payments." size={420} onclose={() => (tripping = false)}>
		<ul>{#each store.trips as x (x.id)}<li><Button onclick={() => void addToTrip(x.id)}>{x.name}</Button></li>{/each}</ul>
	</Sheet>
{/if}

<style>
	.bar { position: fixed; z-index: var(--z-tabbar); left: 50%; translate: -50% 0; bottom: calc(68px + var(--dock-h, 0px) + env(safe-area-inset-bottom)); width: min(calc(100vw - 24px), 560px); display: flex; align-items: center; gap: 8px; padding: 6px 8px 6px 4px; border-radius: var(--r-lg); background: var(--raised); box-shadow: var(--elev), inset 0 0 0 1px var(--hairline); }
	.what { flex: 1; min-width: 0; display: grid; font-size: 14px; line-height: 1.25; }
	.what .num { overflow: hidden; text-overflow: ellipsis; color: var(--dim-1); font-size: 13px; }
	.acts { flex: none; display: flex; align-items: center; gap: 6px; }
	.tall { min-height: 56dvh; }
	ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 8px; }
	@media (min-width: 900px) {
		.bar { position: absolute; bottom: 20px; width: min(calc(100% - 32px), 560px); }
		.tall { min-height: 420px; }
	}
	/* A narrow phone: the count on its own line, the buttons under it. */
	@media (max-width: 479px) {
		.bar { flex-wrap: wrap; gap: 0 8px; padding: 2px 8px 8px 2px; }
		.what { display: flex; justify-content: space-between; gap: 8px; padding-right: 6px; }
		.acts { flex: 1 0 100%; padding-left: 6px; }
		.acts > :global(.b) { flex: 1; }
	}
</style>
