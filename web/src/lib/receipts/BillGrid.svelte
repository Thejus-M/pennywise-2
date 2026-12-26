<script lang="ts">
	// The bills as pictures only. A tap shows what the bill says.
	import { store, M } from '#lib/store.svelte.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import { kindOf, kindTitle } from './kinds.ts';
	import { stateMark, type Row } from './bill-list.ts';
	let { rows, onpick }: { rows: Row[]; onpick: (id: string) => void } = $props();
	const name = (x: Row) => kindTitle(x.r) || (x.txn ? M.transactionDisplayName(x.txn, store.merchantNames) : 'Bill');
</script>

<ul class="grid">
	{#each rows as x (x.r.id)}{@const r = x.r}{@const mark = stateMark(r)}
		<li>
			<button type="button" aria-label="{name(x)}{r.date ? ', ' + M.formatDate(r.date) : ''}{r.total != null ? ', ₹' + M.formatGrouped(r.total) : ''}, {mark.label}" onclick={() => onpick(r.id)}>
				{#if r.thumbPath || r.storedPath}<img src={store.smallPhotoUrl(r.id)} alt="" loading="lazy" decoding="async" />
				{:else}<span class="no"><Icon name={kindOf(r).icon} size={26} /><b>{name(x)}</b></span>{/if}
				{#if r.state === 'unmatched' || r.readState === 'failed'}<i class={mark.tone} title={mark.label}><Icon name={mark.icon as any} size={13} /></i>{/if}
			</button>
		</li>
	{/each}
</ul>

<style>
	.grid { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(min(30%, 150px), 1fr)); gap: 6px; }
	li { min-width: 0; }
	button { position: relative; display: block; width: 100%; aspect-ratio: 3 / 4; overflow: hidden; border-radius: var(--r-md); background: var(--raised); transition: transform 120ms var(--ease); }
	button:active { transform: scale(0.98); }
	button:focus-visible { outline: 2px solid var(--focus); outline-offset: 2px; }
	img { display: block; width: 100%; height: 100%; object-fit: cover; object-position: top; }
	.no { display: grid; place-content: center; justify-items: center; gap: 8px; height: 100%; padding: 8px; color: var(--dim-2); text-align: center; }
	.no b { font-size: 12.5px; font-weight: 600; overflow-wrap: anywhere; }
	i { position: absolute; top: 6px; right: 6px; display: grid; place-items: center; width: 24px; height: 24px; border-radius: 50%; background: var(--surface); color: var(--accent-text); }
	i.bad, i.debit { color: var(--debit); }
	@media (hover: hover) { button:hover img { opacity: 0.88; } }
	@media (prefers-reduced-motion: reduce) { button { transition: none; } }
</style>
