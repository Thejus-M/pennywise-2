<!-- Step 19: what you have and owe, the tax for this financial year under
     both regimes, and tips made by plain rules from your own numbers. -->
<script lang="ts">
	import { api, message } from '#lib/api.ts';
	import { today } from '#lib/dates.ts';
	import { buzz } from '#lib/haptics.ts';
	import { ledger, run } from '#lib/ledger.svelte.ts';
	import { inr } from '#lib/money.ts';
	import { app } from '#lib/session.svelte.ts';
	import Sheet from '#lib/Sheet.svelte';

	type Line = { id: string; name: string; kind: string; value_minor: number; as_of: string | null; rate_bps: number | null; source: 'account' | 'holding' };
	type Regime = { taxable_minor: number; deductions_minor: number; tax_minor: number; rate_x10: number };
	type Profile = { salaried: boolean | null; c80_minor: number; d80_minor: number; nps_minor: number; home_interest_minor: number; hra_minor: number; other_income_minor: number };
	type Wealth = {
		net_worth: { has_minor: number; owes_minor: number; net_minor: number; lines: Line[]; monthly_saving_minor: number; growth_bps: number; projection: { years: number; value_minor: number }[] };
		tax: { fy: number; months_seen: number; income_so_far_minor: number; income_year_minor: number; old: Regime; new: Regime; better: 'old' | 'new'; saves_minor: number; invested_minor: number; profile: Profile };
		tips: { tone: 'warn' | 'good' | 'idea'; title: string; body: string }[];
	};

	const KINDS: [string, string][] = [
		['fd', 'Fixed deposit'],
		['rd', 'Recurring deposit'],
		['epf', 'EPF'],
		['ppf', 'PPF'],
		['nps', 'NPS'],
		['mutual_fund', 'Mutual funds'],
		['stocks', 'Stocks'],
		['gold', 'Gold'],
		['property', 'Property'],
		['vehicle', 'Vehicle'],
		['cash', 'Cash at home'],
		['other_asset', 'Something else I own'],
		['home_loan', 'Home loan'],
		['car_loan', 'Car loan'],
		['personal_loan', 'Personal loan'],
		['education_loan', 'Education loan'],
		['other_loan', 'Other money I owe']
	];
	const kindName = (k: string) => KINDS.find((x) => x[0] === k)?.[1] ?? k.replace('_', ' ');

	let w = $state<Wealth | null>(null);
	let error = $state('');
	async function load() {
		try {
			w = (await api<{ wealth: Wealth }>(`/views/wealth?today=${today()}`)).wealth;
		} catch (e) {
			error = message(e);
		}
	}
	$effect(() => {
		void ledger.seq;
		if (!app.locked) load();
	});

	const rupees = (s: string) => Math.round(Number(String(s).replace(/[,₹\s]/g, '')) * 100) || 0;
	const asR = (m: number) => (m ? String(m / 100) : '');
	const tone = (t: string) => (t === 'warn' ? 'warn' : t === 'good' ? 'ok' : 'in');
	const fyName = (y: number) => `FY ${y}–${String((y + 1) % 100).padStart(2, '0')}`;

	// ---- a holding
	type HForm = { id: string | null; name: string; kind: string; value: string; as_of: string; rate: string };
	let hf = $state<HForm | null>(null);
	let busy = $state(false);
	let formError = $state('');
	function addHolding() {
		buzz('tap');
		formError = '';
		hf = { id: null, name: '', kind: 'fd', value: '', as_of: today(), rate: '' };
	}
	function editHolding(l: Line) {
		if (l.source !== 'holding') return;
		buzz('tap');
		formError = '';
		hf = { id: l.id, name: l.name, kind: l.kind, value: String(Math.abs(l.value_minor) / 100), as_of: l.as_of ?? today(), rate: l.rate_bps === null ? '' : String(l.rate_bps / 100) };
	}
	async function saveHolding() {
		if (!hf) return;
		busy = true;
		formError = '';
		const args = { name: hf.name, kind: hf.kind, value_minor: rupees(hf.value), as_of: hf.as_of, rate_bps: hf.rate.trim() ? Math.round(Number(hf.rate) * 100) : null };
		try {
			if (hf.id) await run('holding.update', { id: hf.id, ...args }, `${hf.name} saved`);
			else await run('holding.add', args, `${hf.name} added`);
			buzz('success');
			hf = null;
		} catch (e) {
			buzz('warn');
			formError = message(e);
		} finally {
			busy = false;
		}
	}
	async function removeHolding(id: string) {
		await run('holding.remove', { id }, 'Removed');
		hf = null;
	}

	// ---- the tax facts
	let pf = $state<Record<string, string>>({});
	let salaried = $state(true);
	let editingTax = $state(false);
	function editTax() {
		if (!w) return;
		buzz('tap');
		const p = w.tax.profile;
		salaried = p.salaried ?? true;
		pf = { c80: asR(p.c80_minor), d80: asR(p.d80_minor), nps: asR(p.nps_minor), home: asR(p.home_interest_minor), hra: asR(p.hra_minor), other: asR(p.other_income_minor) };
		editingTax = true;
	}
	async function saveTax() {
		const value = {
			salaried,
			c80_minor: rupees(pf.c80 ?? ''),
			d80_minor: rupees(pf.d80 ?? ''),
			nps_minor: rupees(pf.nps ?? ''),
			home_interest_minor: rupees(pf.home ?? ''),
			hra_minor: rupees(pf.hra ?? ''),
			other_income_minor: rupees(pf.other ?? '')
		};
		await run('setting.set', { key: 'tax.profile', value }, 'Tax details saved');
		buzz('success');
		editingTax = false;
	}
	const TAX_FIELDS: [string, string, string][] = [
		['c80', '80C: EPF, PPF, ELSS, life cover, children’s fees', 'Up to ₹1,50,000'],
		['d80', '80D: health insurance', 'Your family and parents'],
		['nps', '80CCD(1B): your own NPS', 'Up to ₹50,000'],
		['home', '24(b): home-loan interest', 'Up to ₹2,00,000'],
		['hra', 'HRA that is exempt', 'From your salary slip'],
		['other', 'Income not in these banks', 'Salary paid elsewhere, a bonus']
	];
</script>

<svelte:head><title>Wealth · Pennywise</title></svelte:head>

<h1>Wealth</h1>
{#if error}<p class="error" role="alert">{error}</p>{/if}

{#if w}
	{@const nw = w.net_worth}
	{@const t = w.tax}
	<section class="hero">
		<p class="label">Net worth</p>
		<p class="big num" class:neg={nw.net_minor < 0}>{inr(nw.net_minor, { short: true })}</p>
		<div class="split">
			<div><span class="muted small">You have</span><b class="num in">{inr(nw.has_minor, { short: true })}</b></div>
			<div><span class="muted small">You owe</span><b class="num out">{inr(nw.owes_minor, { short: true })}</b></div>
		</div>
		<div class="bar" aria-hidden="true">
			<span class="has" style="flex: {Math.max(1, nw.has_minor)}"></span>
			<span class="owes" style="flex: {nw.owes_minor}"></span>
		</div>
	</section>

	<section>
		<div class="sechead"><h2>What you have and owe</h2><button class="link" onclick={addHolding}>+ Add</button></div>
		<ul class="lines">
			{#each nw.lines as l (l.source + l.id)}
				<li>
					<button class="line" disabled={l.source === 'account'} onclick={() => editHolding(l)}>
						<span class="nm">
							{l.name}
							<small class="muted">
								{l.source === 'account' ? 'From the bank' : kindName(l.kind)}{l.rate_bps !== null ? ` · ${(l.rate_bps / 100).toFixed(2).replace(/\.?0+$/, '')}%` : ''}{l.source === 'holding' && l.as_of ? ` · as of ${l.as_of}` : ''}
							</small>
						</span>
						<span class="num" class:out={l.value_minor < 0}>{inr(Math.round(l.value_minor / 100) * 100, { short: true })}</span>
					</button>
				</li>
			{/each}
		</ul>
		<p class="muted small">Bank accounts come from the bank. Add an FD, EPF, PPF, gold or a loan yourself, and change its value when you check it.</p>
	</section>

	<section>
		<h2>If you keep saving</h2>
		<p>Saving your usual <b class="num">{inr(nw.monthly_saving_minor, { short: true })}</b> a month, and growing {nw.growth_bps / 100}% a year:</p>
		<ul class="proj">
			{#each nw.projection as p (p.years)}
				<li><span class="muted small">In {p.years} {p.years === 1 ? 'year' : 'years'}</span><b class="num">{inr(Math.round(p.value_minor / 100) * 100, { short: true })}</b></li>
			{/each}
		</ul>
		<p class="muted small">An estimate, not a promise: returns change from year to year.</p>
	</section>

	<section>
		<div class="sechead"><h2>Income tax, {fyName(t.fy)}</h2><button class="link" onclick={editTax}>Your tax details</button></div>
		<p>
			<b class="num">{inr(t.income_so_far_minor, { short: true })}</b> came in over {t.months_seen} {t.months_seen === 1 ? 'month' : 'months'}: about
			<b class="num">{inr(t.income_year_minor, { short: true })}</b> for the year.
		</p>
		<div class="regimes">
			{#each [['new', 'New regime', t.new], ['old', 'Old regime', t.old]] as [key, label, r] (key)}
				{@const reg = r as Regime}
				<div class="regime" class:best={t.better === key}>
					{#if t.better === key}<span class="pill">Lower</span>{/if}
					<span class="muted small">{label}</span>
					<b class="num">{inr(reg.tax_minor, { short: true })}</b>
					<span class="muted small">{(reg.rate_x10 / 10).toFixed(1)}% of income</span>
					<span class="muted small">Deductions {inr(reg.deductions_minor, { short: true })}</span>
				</div>
			{/each}
		</div>
		{#if t.saves_minor > 0}<p>The <b>{t.better} regime</b> saves <b class="num in">{inr(t.saves_minor, { short: true })}</b> this year.</p>{/if}
		{#if t.invested_minor > 0}<p class="muted small">You put {inr(t.invested_minor, { short: true })} into investments this year. Only some (PPF, ELSS, EPF) count for 80C.</p>{/if}
		<p class="muted small">An estimate with the slabs for FY 2026–27, 4% cess, and no surcharge (income above ₹50 lakh). Check with a tax filer before you file.</p>
	</section>

	{#if w.tips.length}
		<section>
			<h2>Tips</h2>
			<ul class="tips">
				{#each w.tips as tip, i (i)}
					<li class="tip t-{tone(tip.tone)}"><b>{tip.title}</b><span>{tip.body}</span></li>
				{/each}
			</ul>
			<p class="muted small">Made from your own numbers by simple rules on this server. No AI, nothing sent out.</p>
		</section>
	{/if}
{/if}

{#if hf}
	{@const f = hf}
	<Sheet title={f.id ? 'Edit' : 'Add what you have or owe'} onclose={() => (hf = null)}>
		<form class="stack" onsubmit={(e) => (e.preventDefault(), saveHolding())}>
			<label>
				Kind
				<select bind:value={f.kind}>
					<optgroup label="You have">{#each KINDS.slice(0, 12) as [k, n] (k)}<option value={k}>{n}</option>{/each}</optgroup>
					<optgroup label="You owe">{#each KINDS.slice(12) as [k, n] (k)}<option value={k}>{n}</option>{/each}</optgroup>
				</select>
			</label>
			<label>Name<input bind:value={f.name} maxlength="80" placeholder={kindName(f.kind)} /></label>
			<label>{f.kind.endsWith('loan') ? 'Still owed' : 'Worth now'}<input bind:value={f.value} inputmode="decimal" placeholder="1,00,000" /></label>
			<label>As of<input type="date" bind:value={f.as_of} /></label>
			<label>Interest a year, % (optional)<input bind:value={f.rate} inputmode="decimal" placeholder="7.1" /></label>
			{#if formError}<p class="error" role="alert">{formError}</p>{/if}
			<button class="primary" type="submit" disabled={busy || !f.name.trim() || !f.value.trim()}>{f.id ? 'Save' : 'Add'}</button>
			{#if f.id}<button type="button" class="link danger" onclick={() => removeHolding(f.id!)}>Remove</button>{/if}
		</form>
	</Sheet>
{/if}

{#if editingTax}
	<Sheet title="Your tax details" onclose={() => (editingTax = false)}>
		<form class="stack" onsubmit={(e) => (e.preventDefault(), saveTax())}>
			<label class="check"><input type="checkbox" bind:checked={salaried} /> I am paid a salary (standard deduction)</label>
			{#each TAX_FIELDS as [k, label, hint] (k)}
				<label>{label}<input bind:value={pf[k]} inputmode="decimal" placeholder="0" /><small class="muted">{hint}</small></label>
			{/each}
			<p class="muted small">For this financial year, in rupees. The bank lines cannot show these.</p>
			<button class="primary" type="submit">Save</button>
		</form>
	</Sheet>
{/if}

<style>
	section {
		margin-top: var(--s-6);
	}
	h2 {
		font-size: var(--t-md);
		color: var(--muted);
		margin: 0 0 var(--s-2);
	}
	.sechead {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: var(--s-2);
	}
	.link {
		background: none;
		padding: 0;
		min-height: 44px;
		color: var(--accent-ink);
	}
	.danger {
		color: var(--out);
	}
	.hero {
		margin-top: var(--s-3);
		background: var(--surface);
		border-radius: 20px;
		padding: var(--s-4);
	}
	.label {
		margin: 0;
		color: var(--muted);
	}
	.big {
		margin: 0;
		font-size: clamp(2.4rem, 11vw, 3.4rem);
		font-weight: 800;
	}
	.big.neg,
	.out {
		color: var(--out);
	}
	.in {
		color: var(--in);
	}
	.split {
		display: flex;
		gap: var(--s-6);
		margin-top: var(--s-2);
	}
	.split div {
		display: grid;
	}
	.bar {
		display: flex;
		gap: 2px;
		height: 8px;
		margin-top: var(--s-3);
		border-radius: 4px;
		overflow: hidden;
	}
	.bar .has {
		background: var(--in);
	}
	.bar .owes {
		background: var(--out);
	}
	.lines,
	.proj,
	.tips {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.line {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: var(--s-3);
		width: 100%;
		min-height: 56px;
		padding: var(--s-2) 0;
		background: none;
		color: var(--fg);
		text-align: left;
		border-bottom: 1px solid var(--line);
		border-radius: 0;
	}
	.line:disabled {
		opacity: 1;
	}
	.nm {
		display: grid;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.proj {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: var(--s-2);
		margin: var(--s-2) 0;
	}
	.proj li {
		display: grid;
		padding: var(--s-2);
		border-radius: 12px;
		background: var(--surface);
	}
	.regimes {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: var(--s-2);
		margin: var(--s-2) 0;
	}
	.regime {
		position: relative;
		display: grid;
		gap: 2px;
		padding: var(--s-3);
		border-radius: 16px;
		background: var(--surface);
	}
	.regime b {
		font-size: var(--t-lg);
	}
	.regime.best {
		box-shadow: inset 0 0 0 2px var(--in);
	}
	.pill {
		position: absolute;
		top: 8px;
		right: 8px;
		font-size: 0.7rem;
		font-weight: 700;
		padding: 1px 8px;
		border-radius: 999px;
		background: color-mix(in srgb, var(--in) 22%, transparent);
		color: var(--in);
	}
	.tips {
		display: grid;
		gap: var(--s-2);
	}
	.tip {
		display: grid;
		gap: 4px;
		padding: var(--s-3);
		border-radius: 14px;
		background: var(--surface);
		border-left: 4px solid var(--c);
	}
	.t-warn {
		--c: var(--out);
	}
	.t-ok {
		--c: var(--in);
	}
	.t-in {
		--c: var(--accent);
	}
	.check {
		display: flex;
		align-items: center;
		gap: var(--s-2);
	}
	label small {
		display: block;
	}
</style>
