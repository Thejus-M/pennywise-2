<script lang="ts">
	// The scan panel: a till printer. The machine bar shows which photo is
	// being read and how far the reading has got; the bill prints out of its
	// slot line by line as the model reads it. Raw switches to the same bill
	// as plain text, with the reader's own output under it.
	import { press } from '#lib/motion.ts';
	import BillSlip from './BillSlip.svelte';
	import { billText, readScan, type ScanPhoto } from './scan-stream.ts';

	let { lines, scanning, onclose }: { lines: string[]; scanning: boolean; onclose?: () => void } = $props();

	const scan = $derived(readScan(lines));
	let picked = $state<string | null>(null);
	let raw = $state(false);
	// Follows the photo being read, unless the user picked another one.
	const shown = $derived<ScanPhoto | null>((picked && scan.photos.find((p) => p.name === picked)) || scan.current);
	const index = $derived(shown ? scan.photos.indexOf(shown) + 1 : 0);
	const live = $derived(!!shown && (shown.stage === 'reading' || shown.stage === 'model'));
	const stageText: Record<string, string> = {
		waiting: 'Waiting',
		reading: 'Reading the photo',
		model: 'Reading the bill',
		done: 'Read',
		failed: 'Could not read it'
	};
	const status = $derived(
		shown
			? `${stageText[shown.stage]}${scan.photos.length > 1 ? ` · ${index} of ${scan.photos.length}` : ''}`
			: scanning
				? 'Starting the reader'
				: lines.length
					? 'Nothing new to read'
					: ''
	);
	const pct = $derived(shown ? Math.round(shown.progress * 100) : 0);
	const text = $derived(raw ? [shown?.bill ? billText(shown.bill) : '', scan.log.join('\n')].filter(Boolean).join('\n\n— reader output —\n\n') : '');
</script>

<section class="machine" class:live class:failed={shown?.stage === 'failed'} aria-label="Receipt reader">
	<div class="bar">
		<span class="led" aria-hidden="true"></span>
		<span class="what">
			<b>{status}</b>
			{#if shown}<span class="file">{shown.name}</span>{/if}
		</span>
		<div class="seg" role="group" aria-label="View">
			<button class:on={!raw} use:press onclick={() => (raw = false)}>Bill</button>
			<button class:on={raw} use:press onclick={() => (raw = true)}>Raw</button>
		</div>
		{#if !scanning && onclose}
			<button class="x" use:press aria-label="Hide" onclick={onclose}>×</button>
		{/if}
	</div>
	<div class="meter" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow={pct}>
		<span style="width: {pct}%"></span>
	</div>
	<div class="slot" aria-hidden="true"></div>

	{#if scan.photos.length > 1}
		<div class="photos">
			{#each scan.photos as p (p.name)}
				<button class="chip s-{p.stage}" class:on={shown === p} use:press onclick={() => (picked = p.name)} title={p.name}>
					<span class="dot"></span>{p.merchant || p.bill?.merchant || p.name}
				</button>
			{/each}
		</div>
	{/if}

	{#if raw}
		<pre class="raw">{text || 'No output yet.'}</pre>
	{:else if shown?.bill}
		<div class="paper" class:streaming={live}>
			{#key shown.name}
				<div class="feed"><BillSlip receipt={shown.bill} readonly /></div>
			{/key}
		</div>
	{:else if shown?.stage === 'failed'}
		<p class="msg">{shown.error || 'The reader could not read this photo.'} It stays in the inbox, so the next scan tries it again.</p>
	{:else if live || scanning}
		<p class="msg wait">Waiting for the first line of the bill…</p>
	{/if}
</section>

<style>
	.machine {
		display: grid;
		gap: 0;
		border-radius: var(--radius-card, 16px);
		background: var(--surface);
		border: 1px solid var(--sep);
		overflow: hidden;
		min-width: 0;
	}
	.bar {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 10px 12px;
		background: var(--sunken);
		min-width: 0;
	}
	.led {
		flex: none;
		width: 10px;
		height: 10px;
		border-radius: 50%;
		background: var(--credit);
		box-shadow: 0 0 0 3px var(--credit-container);
	}
	.live .led {
		background: var(--accent);
		box-shadow: 0 0 0 3px var(--accent-container);
		animation: blink 1s steps(2, start) infinite;
	}
	.failed .led {
		background: var(--debit);
		box-shadow: 0 0 0 3px var(--debit-container);
	}
	@keyframes blink {
		to {
			opacity: 0.35;
		}
	}
	.what {
		flex: 1;
		min-width: 0;
		display: grid;
		font-size: 13px;
		line-height: 1.3;
	}
	.file {
		font-size: 12px;
		color: var(--dim-2);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.seg {
		flex: none;
		display: flex;
		padding: 2px;
		border-radius: var(--r-pill);
		background: var(--fill-normal, var(--chip));
	}
	.seg button,
	.x {
		border: 0;
		background: transparent;
		color: var(--dim-1);
		font: inherit;
		font-size: 12px;
		padding: 4px 10px;
		border-radius: var(--r-pill);
		cursor: pointer;
	}
	.seg button.on {
		background: var(--raised);
		color: var(--fg);
		font-weight: 600;
	}
	.x {
		font-size: 18px;
		line-height: 1;
		padding: 2px 6px;
	}
	.meter {
		height: 3px;
		background: var(--track, var(--sep));
	}
	.meter span {
		display: block;
		height: 100%;
		background: var(--accent);
		transition: width var(--t-md, 240ms) var(--ease-out, ease-out);
	}
	.failed .meter span {
		background: var(--debit);
	}
	/* The printer's paper slot: a dark slit the bill comes out of. */
	.slot {
		height: 8px;
		margin: 0 18px;
		border-radius: 0 0 6px 6px;
		background: linear-gradient(var(--fg), transparent);
		opacity: 0.18;
	}
	.photos {
		display: flex;
		gap: 6px;
		flex-wrap: wrap;
		padding: 10px 12px 0;
	}
	.chip {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		max-width: 180px;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		border: 0;
		border-radius: var(--r-pill);
		padding: 4px 10px;
		font: inherit;
		font-size: 12px;
		background: var(--chip);
		color: var(--dim-1);
		cursor: pointer;
	}
	.chip.on {
		background: var(--chip-active);
		color: var(--fg);
	}
	.dot {
		flex: none;
		width: 6px;
		height: 6px;
		border-radius: 50%;
		background: var(--dim-3);
	}
	.s-done .dot {
		background: var(--credit);
	}
	.s-failed .dot {
		background: var(--debit);
	}
	.s-reading .dot,
	.s-model .dot {
		background: var(--accent);
	}
	.paper {
		padding: 0 26px 14px;
		margin-top: -2px;
		overflow: hidden;
	}
	/* The bill slides out of the slot once, then grows as lines arrive. */
	.feed {
		animation: feed var(--t-slow, 420ms) var(--ease-out, ease-out) both;
		box-shadow: 0 6px 16px rgb(0 0 0 / 0.08);
		border-radius: 0 0 12px 12px;
	}
	@keyframes feed {
		from {
			transform: translateY(-100%);
		}
	}
	/* While it is still printing, the "does not add up" note is not news yet. */
	.streaming :global(.gap) {
		display: none;
	}
	.raw {
		margin: 12px;
		padding: 12px;
		max-height: 360px;
		overflow: auto;
		overscroll-behavior: contain;
		border-radius: var(--r-md);
		background: var(--sunken);
		font-family: var(--mono, ui-monospace, monospace);
		font-size: 12px;
		line-height: 1.45;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	.msg {
		margin: 0;
		padding: 12px;
		font-size: 13px;
		color: var(--dim-2);
	}
	.wait {
		animation: pulse 1.4s ease-in-out infinite;
	}
	@keyframes pulse {
		50% {
			opacity: 0.5;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.feed,
		.wait,
		.live .led {
			animation: none;
		}
	}
</style>
