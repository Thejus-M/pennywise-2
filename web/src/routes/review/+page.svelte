<!-- The review run (build step 8): one payment at a time, big category
     buttons, Skip and Stop. "Every <payee>" teaches a rule as you go. -->
<script lang="ts">
	import { goto } from '$app/navigation';
	import { api, message } from '#lib/api.ts';
	import CatRing from '#lib/CatRing.svelte';
	import GuessCard from '#lib/GuessCard.svelte';
	import { dayLabel } from '#lib/dates.ts';
	import { swipe } from '#lib/gestures.ts';
	import { buzz } from '#lib/haptics.ts';
	import { accountName, ledger, run, type Category, type TxnRow } from '#lib/ledger.svelte.ts';
	import { inr } from '#lib/money.ts';
	import { app } from '#lib/session.svelte.ts';

	let queue = $state<TxnRow[]>([]);
	let skipped = $state<string[]>([]);
	let done = $state(0);
	let error = $state('');
	let loaded = $state(false);
	let busy = $state(false);
	let every = $state(true);
	let parent = $state<Category | null>(null);

	// The local model's guesses (build step 16), and its run.
	type GuessRun = { running: boolean; done: number; total: number; kept: number; error: string | null };
	let guesses = $state<Record<string, { txn_id: string; category_id: string; model: string }>>({});
	let open = $state(0);
	let ready = $state(false);
	let runInfo = $state<GuessRun | null>(null);
	let poll: ReturnType<typeof setTimeout> | null = null;
	async function loadGuesses() {
		try {
			const g = await api('/views/guesses', { quiet: true });
			guesses = Object.fromEntries(g.guesses.map((x: { txn_id: string }) => [x.txn_id, x]));
			open = g.open;
			ready = g.ready;
			runInfo = g.run;
			if (poll) clearTimeout(poll);
			if (g.run.running) poll = setTimeout(loadGuesses, 3000);
		} catch {
			/* the review run works without guesses */
		}
	}
	// Payments the model already categorised and you have not checked yet.
	const guessedIds = $derived(Object.keys(guesses).filter((id) => !queue.some((t) => t.id === id)));
	async function keepAll() {
		busy = true;
		try {
			await run('txn.review_many', { ids: guessedIds.slice(0, 500), reviewed: true }, 'Marked as checked');
			await loadGuesses();
		} catch (e) {
			error = message(e);
		} finally {
			busy = false;
		}
	}
	async function askModel() {
		buzz('tap');
		error = '';
		try {
			await api('/guess/run', { body: {} });
			await loadGuesses();
		} catch (e) {
			error = message(e);
		}
	}
	$effect(() => () => {
		if (poll) clearTimeout(poll);
	});

	async function load() {
		loadGuesses();
		try {
			const r = await api('/views/txns?review=1&limit=200');
			queue = (r.txns as TxnRow[]).filter((t) => !skipped.includes(t.id));
			loaded = true;
		} catch (e) {
			error = message(e);
		}
	}

	$effect(() => {
		if (!app.locked) load();
	});

	const cur = $derived(queue[0]);
	const live = $derived(ledger.categories.filter((c) => !c.archived));
	const OUT = ['expense', 'transfer', 'lent', 'repaid', 'borrowed', 'refund', 'income'];
	const IN = ['income', 'refund', 'reimbursement', 'transfer', 'borrowed', 'repaid', 'lent', 'expense'];
	const tops = $derived.by(() => {
		const order = cur && cur.amount_minor > 0 ? IN : OUT;
		const rank = (c: Category) => (order.indexOf(c.flow) < 0 ? 99 : order.indexOf(c.flow));
		return live.filter((c) => !c.parent_id).sort((a, b) => rank(a) - rank(b));
	});
	const kids = $derived(parent ? live.filter((c) => c.parent_id === parent!.id) : []);

	function next() {
		parent = null;
		queue = queue.slice(1);
		if (!queue.length) load();
	}

	async function pick(c: Category) {
		if (!cur) return;
		if (!parent && live.some((k) => k.parent_id === c.id)) {
			buzz('tap');
			parent = c;
			return;
		}
		busy = true;
		try {
			if (every && cur.payee) await run('payee.teach', { txn_id: cur.id, category_id: c.id }, `Every ${cur.payee} payment: ${c.name}`);
			else await run('txn.categorise', { id: cur.id, category_id: c.id }, `${c.name}`);
			buzz('success');
			done++;
			next();
		} catch (e) {
			buzz('warn');
			error = (e as Error).message;
		} finally {
			busy = false;
		}
	}

	function skip() {
		if (!cur) return;
		buzz('tap');
		skipped = [...skipped, cur.id];
		next();
	}

	async function keep() {
		if (!cur) return;
		busy = true;
		try {
			await run('txn.review', { id: cur.id, reviewed: true }, 'Kept without a category');
			buzz('select');
			done++;
			next();
		} finally {
			busy = false;
		}
	}
</script>

<div class="head">
	<h1>Review</h1>
	<button class="stop" onclick={() => goto('/')}>Stop</button>
</div>

{#if error}<div class="error" role="alert">{error}</div>{/if}

{#if runInfo?.running}
	<div class="ai" role="status">
		<span class="dot" aria-hidden="true"></span>
		Guessing categories on this computer… {runInfo.done} of {runInfo.total}{runInfo.kept ? ` · ${runInfo.kept} guesses` : ''}
		<progress max={runInfo.total || 1} value={runInfo.done}></progress>
	</div>
{:else if ready && open > 0}
	<button class="ai ask" onclick={askModel}>
		Guess categories for {open} {open === 1 ? 'payment' : 'payments'} with the local model
		<span class="muted small">Runs on this computer. Nothing leaves it. Takes a few minutes.</span>
	</button>
{/if}
{#if guessedIds.length}
	<div class="ai">
		The local model set the category of {guessedIds.length} {guessedIds.length === 1 ? 'payment' : 'payments'}. They count already.
		<span class="row">
			<button class="small" disabled={busy} onclick={keepAll}>They look right</button>
		</span>
	</div>
{/if}
{#if runInfo?.error && !runInfo.running}<p class="muted small">The last guess run stopped: {runInfo.error}</p>{/if}

{#if cur}
	<p class="muted small">{queue.length} left{done ? ` · ${done} done` : ''}</p>
	<article class="card-pay" use:swipe={{ left: skip }}>
		<div class="amount big num" class:in={cur.amount_minor > 0} class:out={cur.amount_minor < 0}>
			{inr(cur.amount_minor, { sign: true })}
		</div>
		<div class="who">{cur.payee ?? cur.text}</div>
		<div class="muted small">{dayLabel(cur.booked_on)} · {accountName(cur.account_id)}</div>
		{#if cur.payee}<div class="muted small narration">{cur.text}</div>{/if}
	</article>

	{#if guesses[cur.id]}
		<GuessCard
			guess={guesses[cur.id]}
			payee={cur.payee}
			ondone={() => {
				done++;
				next();
				loadGuesses();
			}}
		/>
		<p class="muted small">Or pick another:</p>
	{/if}

	{#if cur.payee}
		<label class="every">
			<input type="checkbox" bind:checked={every} />
			Use it for every {cur.payee} payment
		</label>
	{/if}

	{#if parent}
		<button class="crumb" onclick={() => (parent = null)}>
			<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M15 6l-6 6 6 6" /></svg>All categories
		</button>
	{/if}
	<div class="grid">
		{#if parent}
			<button class="cell" disabled={busy} onclick={() => pick(parent!)}>
				<CatRing id={parent.id} size={48} />
				<span>{parent.name} (general)</span>
			</button>
		{/if}
		{#each parent ? kids : tops as c (c.id)}
			<button class="cell" disabled={busy} onclick={() => pick(c)}>
				<CatRing id={c.id} size={48} badge={false} />
				<span>{c.name}</span>
			</button>
		{/each}
	</div>

	<div class="row actions">
		<button onclick={skip}>Skip</button>
		<button onclick={keep} disabled={busy}>Keep without one</button>
	</div>
	<p class="muted small hint">Swipe the payment left to skip it.</p>
{:else if loaded}
	<div class="empty">
		<p class="empty-title">All clear</p>
		<p class="muted">{done ? `You sorted ${done} ${done === 1 ? 'payment' : 'payments'}.` : 'Every payment has a category.'}</p>
		<a class="button" href="/">Back to Home</a>
	</div>
{/if}

<style>
	.head {
		display: flex;
		justify-content: space-between;
		align-items: center;
	}
	.stop {
		background: var(--surface);
	}
	.card-pay {
		display: grid;
		gap: 4px;
		padding: var(--s-4);
		margin: var(--s-2) 0 var(--s-3);
		border-radius: var(--radius-sheet);
		background: var(--surface);
		touch-action: pan-y;
	}
	.who {
		font-size: var(--t-lg);
		font-weight: 650;
		overflow-wrap: anywhere;
	}
	.narration {
		overflow-wrap: anywhere;
	}
	.every {
		display: flex;
		align-items: center;
		gap: var(--s-2);
		min-height: 44px;
		font-weight: 600;
	}
	.crumb {
		background: none;
		padding: 0;
		color: var(--muted);
		min-height: 40px;
	}
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(96px, 1fr));
		gap: var(--s-1);
	}
	.cell {
		display: grid;
		justify-items: center;
		align-content: start;
		gap: 6px;
		padding: var(--s-3) var(--s-1) var(--s-2);
		min-height: 104px;
		border-radius: var(--radius);
		background: transparent;
		font-size: var(--t-xs);
		font-weight: 600;
		line-height: 1.2;
		text-align: center;
	}
	.cell:active {
		background: var(--press);
	}
	.actions {
		margin-top: var(--s-4);
		gap: var(--s-2);
	}
	.hint {
		text-align: center;
	}
	.ai {
		display: grid;
		gap: 4px;
		width: 100%;
		padding: var(--s-3);
		margin: var(--s-2) 0;
		border-radius: var(--radius);
		background: var(--surface);
		text-align: left;
		color: var(--fg);
	}
	.ai.ask {
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 45%, transparent);
		font-weight: 650;
	}
	.ai progress {
		width: 100%;
		accent-color: var(--accent);
	}
	.dot {
		width: 8px;
		height: 8px;
		border-radius: 50%;
		background: var(--accent);
		animation: pulse 1.2s ease-in-out infinite;
	}
	@keyframes pulse {
		50% {
			opacity: 0.3;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.dot {
			animation: none;
		}
	}
	.empty {
		text-align: center;
		padding: var(--s-8) 0;
	}
</style>
