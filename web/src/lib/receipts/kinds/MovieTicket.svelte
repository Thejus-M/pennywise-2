<script lang="ts">
	// A movie ticket: the film and the seats on the ticket, and under the tear
	// line the whole cost, on the same paper as any bill.
	import { store, M } from '#lib/store.svelte.ts';
	import { net } from '#lib/settings/tune.svelte.ts';
	import Button from '#lib/ui/Button.svelte';
	import InlineEdit from '#lib/ui/InlineEdit.svelte';
	import { empties } from '#lib/receipts/empties.ts';
	import BillPaper from '../BillPaper.svelte';
	import Fact from './Fact.svelte';

	let { receipt, txn = null, editable = false, arrange = false, compact = false, active = $bindable(null), onsplit }: { receipt: any; txn?: any; editable?: boolean; arrange?: boolean; compact?: boolean; active?: string | null; onsplit?: () => void } = $props();
	const blank = empties();
	/** Has this value, or it can be added now. */
	const show = (v: unknown) => (v !== null && v !== undefined && v !== '') || (editable && blank());
	const t = $derived(receipt.ticket ?? {});
	const save = (name: string, what: string) => (v: string | number | null) => store.editBill(receipt.id, [{ op: 'block', block: 'ticket', set: { [name]: v } }], `${what} saved.`);
	const poster = $derived(store.posterUrl(receipt));
	/** The address of a picture that did not load: the ticket then looks like one without a poster. */
	let gone = $state('');
	// No poster on the photo: the poster sources are asked for it, once, with the name of the film and nothing else.
	$effect(() => {
		if (!poster && t.film) void net.may('net_films', true).then((yes) => void (yes && store.autoPoster(receipt)));
	});
	let looking = $state(false);
	let found = $state.raw<any[] | null>(null);
	let error = $state('');
	async function look(take = '', list = false) {
		if (!(await net.may('net_films'))) return;
		[looking, error] = [true, ''];
		try {
			found = await store.findPoster(receipt, take, list);
			gone = '';
		} catch (e) {
			error = (e as Error).message;
		}
		looking = false;
	}
	const meta = $derived([t.rating, t.language, t.format].filter(Boolean));
</script>

<article class="ticket" aria-label="Movie ticket{t.film ? ': ' + t.film : ''}">
	<div class="stub" class:art={poster && poster !== gone}>
		{#if poster && poster !== gone}<img class="poster" src={poster} alt="Poster of {t.film || 'the film'}" width="72" height="108" onerror={() => (gone = poster)} />{/if}
		<header>
			{#if show(t.film)}<h3><InlineEdit value={t.film} label="Film" {editable} empty="Add the film" onsave={save('film', 'Film')} /></h3>{/if}
			{#if meta.length}<p class="meta">{#each meta as m (m)}<span>{m}</span>{/each}</p>{/if}
			{#if show(receipt.merchant)}<p class="hall"><InlineEdit value={receipt.merchant} label="Theatre" {editable} empty="Add the theatre" onsave={(value) => store.editBill(receipt.id, [{ op: 'head', field: 'merchant', value }], 'Theatre saved.')} /></p>{/if}
		</header>
		{#if show(t.seats || t.tickets)}<div class="seats"><small>{t.tickets ? `${t.tickets} ticket${t.tickets === 1 ? '' : 's'}` : 'Seats'}</small><b class="num"><InlineEdit value={t.seats} label="Seats" {editable} empty="Add seats" allowEmpty align="right" onsave={save('seats', 'Seats')} /></b></div>{/if}
		<dl>
			<Fact label="Show date" value={t.date} text={t.date ? M.formatDate(t.date) : ''} kind="date" {editable} onsave={save('date', 'Show date')} />
			<Fact label="Show time" value={t.time} text={t.time ? M.formatClock(t.time) : ''} kind="time" {editable} onsave={save('time', 'Show time')} />
			<Fact label="Screen" value={t.screen} {editable} onsave={save('screen', 'Screen')} />
			<Fact label="Booking ID" value={t.booking_id} mono {editable} onsave={save('booking_id', 'Booking ID')} />
		</dl>
	</div>
	{#if t.film && editable && (!poster || poster === gone || found || arrange)}
		<div class="find">
			{#if found?.length}
				<p>Which film?</p>
				<ul>{#each found as x (x.title)}<li><button type="button" disabled={looking} onclick={() => look(x.title)}><img src="data:{x.mime};base64,{x.image_b64}" alt="" /><b>{x.title}</b><small>{x.what}</small></button></li>{/each}</ul>
			{:else}
				<Button small kind="quiet" icon="search" busy={looking} disabled={store.offline} onclick={() => look('', !!poster && poster !== gone)}>{poster && poster !== gone ? 'Another poster' : 'Find the poster'}</Button>
				{#if found || error}<p role="status">{error || 'No film with this name was found. Correct the name of the film and try again.'}</p>{/if}
			{/if}
		</div>
	{/if}
	<div class="tear" aria-hidden="true"></div>
	<div class="cost"><BillPaper {receipt} {txn} {editable} {arrange} {compact} bare bind:active {onsplit} /></div>
</article>

<style>
	.ticket { --notch: 9px; container-type: inline-size; min-width: 0; filter: drop-shadow(0 0 0.5px rgb(var(--fg-rgb) / 0.55)); }
	.stub { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 10px 14px; padding: 14px 16px 12px; border-radius: var(--r-lg) var(--r-lg) 0 0; background: radial-gradient(circle var(--notch) at 0 100%, transparent 97%, var(--surface)) left / 51% 100% no-repeat, radial-gradient(circle var(--notch) at 100% 100%, transparent 97%, var(--surface)) right / 51% 100% no-repeat; }
	.stub.art { grid-template-columns: 72px minmax(0, 1fr) auto; }
	.poster { display: block; width: 72px; height: 108px; object-fit: cover; border-radius: var(--r-md); box-shadow: 0 2px 10px rgb(0 0 0 / 0.28); }
	/* On a narrow ticket the seats go under the names, beside the poster. */
	@container (max-width: 419px) {
		.stub.art { grid-template-columns: 72px minmax(0, 1fr); gap: 4px 14px; }
		.art .poster { grid-row: 1 / 3; }
		.art .seats { max-width: none; display: flex; align-items: baseline; gap: 8px; text-align: left; }
		.art .seats b { font-size: 16px; }
		.art dl { margin-top: 4px; }
	}
	.find { padding: 0 16px 6px; background: var(--surface); }
	.find p { color: var(--dim-2); font-size: 13px; }
	.find ul { list-style: none; margin: 8px 0 0; padding: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(96px, 1fr)); gap: 10px; }
	.find li button { display: grid; gap: 3px; width: 100%; align-content: start; text-align: left; font-size: 13px; overflow-wrap: anywhere; }
	.find li img { width: 100%; aspect-ratio: 2 / 3; object-fit: cover; border-radius: var(--r-md); }
	.find small { color: var(--dim-2); font-size: 12px; }
	.cost { padding: 4px 0 0; border-radius: 0 0 var(--r-lg) var(--r-lg); background: radial-gradient(circle var(--notch) at 0 0, transparent 97%, var(--surface)) left / 51% 100% no-repeat, radial-gradient(circle var(--notch) at 100% 0, transparent 97%, var(--surface)) right / 51% 100% no-repeat; }
	.tear { height: 0; margin: 0 16px -2px; border-top: 2px dashed rgb(var(--fg-rgb) / 0.24); position: relative; z-index: 1; }
	header { min-width: 0; display: grid; gap: 3px; justify-items: start; align-content: start; }
	h3, p { margin: 0; }
	h3 { font-size: 18px; line-height: 1.2; font-weight: 750; letter-spacing: -0.015em; overflow-wrap: anywhere; }
	.meta { display: flex; flex-wrap: wrap; gap: 6px; }
	.meta span { padding: 1px 8px; border-radius: var(--r-sm); background: var(--chip); font-size: 12px; font-weight: 700; color: var(--dim-1); }
	.hall { font-size: 13px; color: var(--dim-1); overflow-wrap: anywhere; }
	.seats { max-width: 9em; display: grid; justify-items: end; align-content: start; gap: 1px; text-align: right; }
	.seats small { font-size: 12px; color: var(--dim-2); }
	.seats b { font-size: 18px; font-weight: 750; overflow-wrap: anywhere; }
	dl { grid-column: 1 / -1; margin: 0; display: flex; flex-wrap: wrap; gap: 8px 16px; }
</style>
