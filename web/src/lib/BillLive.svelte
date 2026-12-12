<!-- A bill while it is read (build step 15): the bill filling in as the model
     writes it, or the model's raw text. The text lives only in the server's
     memory while the read runs. -->
<script lang="ts">
	import { api, ApiError } from './api.ts';
	import { liveBill, progressOf } from './billStream.ts';
	import { buzz } from './haptics.ts';
	import { inr } from './money.ts';

	let { id }: { id: string } = $props();

	type Live = { stage: 'none' | 'waiting' | 'reading'; text?: string; place?: number; of?: number };
	let live = $state<Live>({ stage: 'waiting' });
	let raw = $state(false);
	let rawBox = $state<HTMLElement>();

	$effect(() => {
		let stop = false;
		const tick = async () => {
			try {
				live = await api<Live>(`/bills/${encodeURIComponent(id)}/live`, { quiet: true });
			} catch (e) {
				// 404: the read has ended (the sheet refreshes from the change feed).
				// 401/423: logged out or locked; stop asking.
				if (e instanceof ApiError && [401, 404, 423].includes(e.status)) return;
			}
			if (!stop) setTimeout(tick, 900);
		};
		tick();
		return () => (stop = true);
	});

	const text = $derived(live.text ?? '');
	const bill = $derived(liveBill(text));
	const progress = $derived(live.stage === 'reading' ? progressOf(text) : 0);
	const rs = (n: number | null) => (n === null ? '' : inr(Math.round(n * 100)));

	$effect(() => {
		void text;
		if (raw && rawBox) rawBox.scrollTop = rawBox.scrollHeight;
	});
</script>

<div class="live">
	<div class="bar">
		<span class="dot" aria-hidden="true"></span>
		<span class="what">
			{live.stage === 'reading' ? 'Reading the bill' : 'Waiting its turn'}
			{#if live.of && live.of > 1}<span class="muted"> · {live.place} of {live.of}</span>{/if}
		</span>
		<button class="raw" aria-pressed={raw} onclick={() => ((raw = !raw), buzz('tap'))}>Raw</button>
	</div>
	<div class="track" aria-hidden="true"><i style="width: {Math.round(progress * 100)}%"></i></div>

	{#if raw}
		<pre class="slip text" bind:this={rawBox}>{text || 'Nothing written yet.'}</pre>
	{:else}
		<div class="slip">
			{#if bill?.merchant}<div class="centre shop">{bill.merchant}</div>{:else}<div class="centre muted">
					{live.stage === 'reading' ? 'Waiting for the first line…' : 'Another bill is being read first.'}
				</div>{/if}
			{#if bill?.date || bill?.invoice}
				<div class="centre muted small">{[bill.date, bill.invoice ? `Bill ${bill.invoice}` : ''].filter(Boolean).join(' · ')}</div>
			{/if}
			{#if bill?.items.length}
				<ul>
					{#each bill.items as it, i (i)}
						<li><span>{it.description || 'Item'}{it.qty && it.qty !== 1 ? ` × ${it.qty}` : ''}</span><span class="num">{rs(it.amount)}</span></li>
					{/each}
				</ul>
			{/if}
			{#if bill && (bill.subtotal !== null || bill.discount !== null || bill.tax !== null || bill.roundOff !== null)}
				<ul class="extra">
					{#if bill.subtotal !== null}<li><span>Subtotal</span><span class="num">{rs(bill.subtotal)}</span></li>{/if}
					{#if bill.discount}<li><span>Discount</span><span class="num">{rs(-Math.abs(bill.discount))}</span></li>{/if}
					{#if bill.tax}<li><span>GST</span><span class="num">{rs(bill.tax)}</span></li>{/if}
					{#if bill.roundOff}<li><span>Round off</span><span class="num">{rs(bill.roundOff)}</span></li>{/if}
				</ul>
			{/if}
			{#if bill?.total !== null && bill?.total !== undefined}
				<div class="total"><span>Total</span><span class="num">{rs(bill.total)}</span></div>
			{/if}
		</div>
	{/if}
	<p class="muted small">A few minutes a bill. It runs on this server; the photo never leaves it.</p>
</div>

<style>
	.live {
		display: grid;
		gap: var(--s-2);
	}
	.bar {
		display: flex;
		align-items: center;
		gap: var(--s-2);
	}
	.what {
		flex: 1;
		font-weight: 650;
	}
	.dot {
		width: 9px;
		height: 9px;
		border-radius: 50%;
		background: var(--warn);
	}
	@media (prefers-reduced-motion: no-preference) {
		.dot {
			animation: pulse 1.2s ease-in-out infinite;
		}
	}
	@keyframes pulse {
		50% {
			opacity: 0.3;
		}
	}
	.raw {
		min-height: 40px;
		padding: 0 var(--s-3);
		background: var(--surface);
		color: var(--accent-ink);
		font-size: var(--t-sm);
	}
	.raw[aria-pressed='true'] {
		background: var(--accent);
		color: var(--on-accent);
	}
	.track {
		height: 3px;
		border-radius: 2px;
		background: var(--line);
		overflow: hidden;
	}
	.track i {
		display: block;
		height: 100%;
		background: var(--accent-ink);
		transition: width 0.4s cubic-bezier(0.16, 1, 0.3, 1);
	}
	.slip {
		display: grid;
		gap: 4px;
		padding: var(--s-3);
		border-radius: var(--radius);
		background: var(--surface);
		font-family: ui-monospace, 'JetBrains Mono', monospace;
		font-size: 14px;
	}
	pre.slip {
		margin: 0;
		max-height: 40vh;
		overflow: auto;
		white-space: pre-wrap;
		word-break: break-word;
		font-size: 12px;
	}
	.centre {
		text-align: center;
	}
	.shop {
		font-weight: 700;
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 4px 0 0;
		border-top: 1px dashed var(--line);
	}
	li,
	.total {
		display: flex;
		justify-content: space-between;
		gap: var(--s-3);
		padding: 2px 0;
	}
	.extra li {
		color: var(--muted);
	}
	.total {
		font-weight: 800;
		border-top: 1px solid var(--fg);
		padding-top: 6px;
	}
</style>
