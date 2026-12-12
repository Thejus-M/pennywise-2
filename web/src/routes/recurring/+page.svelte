<!-- Recurring payments (build step 14): rent, subscriptions, EMIs, SIPs,
     salary. Each series is matched to bank lines by payee and amount: paid
     this cycle, due, or not seen in the bank. Series found in the bank lines
     are offered with "Track". -->
<script lang="ts">
	import { api, message } from '#lib/api.ts';
	import CategoryPicker from '#lib/CategoryPicker.svelte';
	import { dayLabel, today } from '#lib/dates.ts';
	import { buzz } from '#lib/haptics.ts';
	import { categoryLabel, ledger, run } from '#lib/ledger.svelte.ts';
	import { inr } from '#lib/money.ts';
	import { app } from '#lib/session.svelte.ts';
	import Sheet from '#lib/Sheet.svelte';
	import { downloadIcs, toIcs } from '#lib/ics.ts';

	type Hit = { txn_id: string; booked_on: string; amount_minor: number };
	type Series = {
		id: string;
		name: string;
		kind: string;
		payee_id: string | null;
		account_id: string | null;
		category_id: string | null;
		amount_minor: number;
		tolerance_pct: number;
		cadence: string;
		start_on: string;
		ended_on: string | null;
		note: string | null;
		state: 'paid' | 'due' | 'late' | 'ended' | 'not_started';
		due_on: string | null;
		next_on: string | null;
		in_days: number | null;
		monthly_minor: number;
		hits: Hit[];
		changed_minor: number | null;
		missed_on: string | null;
	};
	type Suggestion = { payee_id: string; name: string; category_id: string | null; account_id: string; amount_minor: number; cadence: string; last_on: string; next_on: string; count: number };

	const KINDS: [string, string][] = [
		['bill', 'Bill'],
		['subscription', 'Subscription'],
		['rent', 'Rent'],
		['emi', 'Loan EMI'],
		['sip', 'SIP / investment'],
		['insurance', 'Insurance'],
		['income', 'Income'],
		['other', 'Other']
	];
	const EVERY: Record<string, string> = { weekly: 'every week', monthly: 'every month', quarterly: 'every 3 months', yearly: 'every year' };

	let series = $state<Series[] | null>(null);
	let suggestions = $state<Suggestion[]>([]);
	let error = $state('');
	let showEnded = $state(false);

	async function load() {
		try {
			const r = await api<{ series: Series[]; suggestions: Suggestion[] }>(`/views/recurring?today=${today()}`);
			series = r.series;
			suggestions = r.suggestions;
		} catch (e) {
			error = message(e);
		}
	}
	$effect(() => {
		void ledger.seq;
		if (!app.locked) load();
	});

	const live = $derived((series ?? []).filter((s) => s.state !== 'ended'));
	const ended = $derived((series ?? []).filter((s) => s.state === 'ended'));
	const outMonthly = $derived(live.filter((s) => s.amount_minor < 0).reduce((a, s) => a - s.monthly_minor, 0));
	const late = $derived(live.filter((s) => s.state === 'late').length);

	function when(s: Series): string {
		if (s.state === 'paid') return `Paid · next ${dayLabel(s.next_on!)}`;
		if (s.state === 'late') return `Not seen in the bank · due ${dayLabel(s.due_on!)}`;
		if (s.state === 'ended') return `Ended ${s.ended_on ? dayLabel(s.ended_on) : ''}`;
		const n = s.in_days ?? 0;
		const missed = s.missed_on ? `Missed ${dayLabel(s.missed_on)} · ` : '';
		return missed + (n === 0 ? 'Due today' : n > 0 ? `Due in ${n} day${n === 1 ? '' : 's'} · ${dayLabel(s.due_on!)}` : `Due ${dayLabel(s.due_on!)}`);
	}

	// The add / edit sheet.
	type Form = { id: string | null; name: string; kind: string; payee_id: string | null; account_id: string | null; category_id: string; amount: string; dir: 'out' | 'in'; cadence: string; start_on: string; note: string };
	let form = $state<Form | null>(null);
	let busy = $state(false);
	let formError = $state('');
	function blank(): Form {
		return { id: null, name: '', kind: 'bill', payee_id: null, account_id: null, category_id: '', amount: '', dir: 'out', cadence: 'monthly', start_on: today(), note: '' };
	}
	function edit(s: Series) {
		buzz('tap');
		form = {
			id: s.id,
			name: s.name,
			kind: s.kind,
			payee_id: s.payee_id,
			account_id: s.account_id,
			category_id: s.category_id ?? '',
			amount: String(Math.abs(s.amount_minor) / 100),
			dir: s.amount_minor < 0 ? 'out' : 'in',
			cadence: s.cadence,
			start_on: s.start_on,
			note: s.note ?? ''
		};
	}
	function track(g: Suggestion) {
		buzz('tap');
		form = {
			...blank(),
			name: g.name,
			kind: g.amount_minor > 0 ? 'income' : 'bill',
			payee_id: g.payee_id,
			category_id: g.category_id ?? '',
			amount: String(Math.abs(g.amount_minor) / 100),
			dir: g.amount_minor < 0 ? 'out' : 'in',
			cadence: g.cadence,
			start_on: g.next_on
		};
	}
	async function save() {
		if (!form) return;
		const rupees = Number(form.amount.replace(/[,₹\s]/g, ''));
		if (!form.name.trim() || !Number.isFinite(rupees) || rupees <= 0) {
			formError = 'Give it a name and an amount.';
			return;
		}
		busy = true;
		formError = '';
		const args = {
			name: form.name,
			kind: form.kind,
			payee_id: form.payee_id,
			account_id: form.account_id,
			category_id: form.category_id || null,
			amount_minor: Math.round(rupees * 100) * (form.dir === 'out' ? -1 : 1),
			cadence: form.cadence,
			start_on: form.start_on,
			note: form.note.trim() || null
		};
		try {
			if (form.id) await run('recurring.update', { id: form.id, ...args }, 'Saved');
			else await run('recurring.add', args, `Tracking ${form.name}`);
			buzz('select');
			form = null;
		} catch (e) {
			buzz('warn');
			formError = message(e);
		} finally {
			busy = false;
		}
	}
	async function endIt(id: string, ended: boolean) {
		await run('recurring.end', { id, ended_on: ended ? null : today() }, ended ? 'Started again' : 'Marked as ended');
		form = null;
	}
	async function removeIt(id: string) {
		await run('recurring.remove', { id }, 'Removed');
		form = null;
	}
	async function calendar() {
		buzz('tap');
		type C = { name: string; statements: { id: string; due_on: string; left_minor: number; state: string }[] };
		let dues: { id: string; title: string; on: string; amount_minor: number }[] = [];
		try {
			const r = await api<{ cards: C[] }>(`/views/cards?today=${today()}`, { quiet: true });
			dues = r.cards.flatMap((c) =>
				c.statements
					.filter((s) => s.state !== 'paid' && s.state !== 'in_credit')
					.map((s) => ({ id: s.id, title: `${c.name} bill due`, on: s.due_on, amount_minor: s.left_minor }))
			);
		} catch {
			dues = [];
		}
		downloadIcs(toIcs(live, dues));
	}

	async function dismiss(g: Suggestion) {
		buzz('tap');
		await run('recurring.dismiss', { payee_id: g.payee_id }, `${g.name}: not recurring`);
	}
</script>

<svelte:head><title>Recurring · Pennywise</title></svelte:head>

<div class="top">
	<h1>Recurring</h1>
	<button class="primary" onclick={() => ((form = blank()), buzz('tap'))}>+ Add</button>
</div>
{#if error}<p class="err">{error}</p>{/if}

{#if series === null}
	<p class="muted">Loading…</p>
{:else}
	{#if live.length}
		<p class="lead">
			About <strong class="num">{inr(outMonthly)}</strong> a month goes out on {live.filter((s) => s.amount_minor < 0).length} recurring payments{#if late}<span class="late">{late} not seen</span>{/if}
		</p>
		<section class="card">
			<ul class="list">
				{#each live as s (s.id)}
					<li>
						<button class="row-btn" onclick={() => edit(s)}>
							<span class="main">
								<span class="name">{s.name}</span>
								<span class="small {s.state}">{when(s)}</span>
								<span class="muted small">{EVERY[s.cadence]}{s.category_id ? ` · ${categoryLabel(s.category_id)}` : ''}</span>
								{#if s.changed_minor}<span class="small changed">Last one was {inr(Math.abs(s.amount_minor + s.changed_minor))}, {s.changed_minor * Math.sign(s.amount_minor) > 0 ? 'more' : 'less'} than usual</span>{/if}
							</span>
							<span class="num amt" class:in={s.amount_minor > 0}>{inr(Math.abs(s.amount_minor))}</span>
						</button>
					</li>
				{/each}
			</ul>
		</section>
	{:else if !suggestions.length}
		<section class="card empty">
			<p>No recurring payments yet. Tap <strong>+ Add</strong> for rent, a subscription or an EMI. After a few months of bank lines, Pennywise also finds them for you.</p>
		</section>
	{/if}

	{#if suggestions.length}
		<h2>Found in your bank</h2>
		<section class="card">
			<ul class="list">
				{#each suggestions as g (g.payee_id + g.amount_minor)}
					<li class="sug">
						<span class="main">
							<span class="name">{g.name}</span>
							<span class="muted small">{inr(Math.abs(g.amount_minor))} {EVERY[g.cadence]} · seen {g.count} times · next {dayLabel(g.next_on)}</span>
						</span>
						<span class="acts">
							<button class="primary" onclick={() => track(g)}>Track</button>
							<button onclick={() => dismiss(g)} aria-label="{g.name} is not recurring">Not recurring</button>
						</span>
					</li>
				{/each}
			</ul>
		</section>
	{/if}

	{#if ended.length}
		<button class="link" onclick={() => (showEnded = !showEnded)}>{showEnded ? 'Hide ended' : `Ended (${ended.length})`}</button>
		{#if showEnded}
			<section class="card">
				<ul class="list">
					{#each ended as s (s.id)}
						<li>
							<button class="row-btn" onclick={() => edit(s)}>
								<span class="main"><span class="name">{s.name}</span><span class="muted small">{when(s)}</span></span>
								<span class="num amt muted">{inr(Math.abs(s.amount_minor))}</span>
							</button>
						</li>
					{/each}
				</ul>
			</section>
		{/if}
	{/if}
{/if}

{#if series?.length}
	<p class="cal"><button onclick={calendar}>Add to my calendar (.ics)</button></p>
	<p class="muted small">A file with each recurring payment as a repeating event and each unpaid card bill, with a reminder a day before. Open it with your calendar app.</p>
{/if}

{#if form}
	{@const f = form}
	{@const current = (series ?? []).find((s) => s.id === f.id)}
	<Sheet title={f.id ? f.name || 'Recurring payment' : 'Add a recurring payment'} onclose={() => (form = null)}>
		<form class="stack" onsubmit={(e) => (e.preventDefault(), save())}>
			<label>Name<input bind:value={f.name} placeholder="Rent, Netflix, Car EMI" maxlength="80" /></label>
			<div class="seg" role="group" aria-label="Direction">
				<button type="button" aria-pressed={f.dir === 'out'} onclick={() => (f.dir = 'out')}>Money out</button>
				<button type="button" aria-pressed={f.dir === 'in'} onclick={() => (f.dir = 'in')}>Money in</button>
			</div>
			<div class="two">
				<label>Amount ₹<input inputmode="decimal" bind:value={f.amount} placeholder="499" /></label>
				<label>
					How often
					<select bind:value={f.cadence}>
						<option value="weekly">Every week</option>
						<option value="monthly">Every month</option>
						<option value="quarterly">Every 3 months</option>
						<option value="yearly">Every year</option>
					</select>
				</label>
			</div>
			<div class="two">
				<label>
					Kind
					<select bind:value={f.kind}>{#each KINDS as [k, l] (k)}<option value={k}>{l}</option>{/each}</select>
				</label>
				<label>First due day<input type="date" bind:value={f.start_on} /></label>
			</div>
			<div class="cat">
				<span class="muted small">Category</span>
				<CategoryPicker value={f.category_id} direction={f.dir} onchange={(v) => (f.category_id = v)} />
			</div>
			<label>Note<input bind:value={f.note} maxlength="500" placeholder="Optional" /></label>
			{#if !f.payee_id}<p class="muted small">Without a payee, bank lines whose text has this name count as payments.</p>{/if}
			{#if formError}<p class="err">{formError}</p>{/if}
			<button class="primary" type="submit" disabled={busy}>{f.id ? 'Save' : 'Track it'}</button>
		</form>
		{#if current}
			{#if current.hits.length}
				<h3>Seen in the bank</h3>
				<ul class="hits">
					{#each current.hits as h (h.txn_id)}
						<li>
							<button class="hit" onclick={() => (ledger.openTxn = h.txn_id)}>
								<span>{dayLabel(h.booked_on)}</span><span class="num">{inr(Math.abs(h.amount_minor))}</span>
							</button>
						</li>
					{/each}
				</ul>
			{/if}
			<div class="row">
				<button onclick={() => endIt(current.id, current.state === 'ended')}>{current.state === 'ended' ? 'Start again' : 'It ended'}</button>
				<button class="link danger" onclick={() => removeIt(current.id)}>Remove</button>
			</div>
		{/if}
	</Sheet>
{/if}

<style>
	.cal {
		margin: var(--s-5) 0 var(--s-1);
	}
	.top {
		display: flex;
		justify-content: space-between;
		align-items: center;
	}
	.lead {
		margin: 0 0 var(--s-3);
	}
	.late {
		margin-left: var(--s-2);
		padding: 2px 10px;
		border-radius: 999px;
		background: var(--out, #c33);
		color: #fff;
		font-size: var(--t-sm);
		font-weight: 700;
	}
	h2 {
		font-size: var(--t-base);
		margin: var(--s-5) 0 var(--s-2);
	}
	h3 {
		margin: var(--s-5) 0 var(--s-2);
		font-size: var(--t-base);
	}
	.list,
	.hits {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.row-btn {
		display: flex;
		align-items: center;
		gap: var(--s-3);
		width: 100%;
		background: none;
		text-align: left;
		min-height: 64px;
		padding: var(--s-2) 0;
	}
	.main {
		flex: 1;
		display: grid;
		gap: 2px;
		min-width: 0;
	}
	.name {
		font-weight: 700;
	}
	.amt {
		font-weight: 700;
	}
	.amt.in {
		color: var(--in);
	}
	.paid {
		color: var(--in);
	}
	.late {
		color: #fff;
	}
	.small.late {
		background: none;
		color: var(--out);
		padding: 0;
		margin: 0;
		font-weight: 700;
	}
	.due {
		color: var(--accent-ink);
	}
	.changed {
		color: var(--accent-ink);
	}
	.sug {
		display: grid;
		gap: var(--s-2);
		padding: var(--s-3) 0;
		border-bottom: 1px solid var(--surface);
	}
	.acts {
		display: flex;
		gap: var(--s-2);
	}
	.two {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: var(--s-2);
	}
	.cat {
		display: grid;
		gap: 4px;
	}
	.hit {
		display: flex;
		justify-content: space-between;
		width: 100%;
		background: none;
		min-height: 44px;
	}
	.row {
		display: flex;
		gap: var(--s-3);
		align-items: center;
		margin-top: var(--s-4);
	}
	.link {
		background: none;
		color: var(--accent-ink);
		min-height: 44px;
	}
	.danger {
		color: var(--out);
	}
	.err {
		color: var(--out);
	}
</style>
