<!-- Every category and its subcategories, each with its icon. Tap one to see
     its payments. Totals are this month's spending or money in. -->
<script lang="ts">
	import { api } from '#lib/api.ts';
	import CatRing from '#lib/CatRing.svelte';
	import { thisMonth } from '#lib/dates.ts';
	import { ledger, type Category } from '#lib/ledger.svelte.ts';
	import { inr } from '#lib/money.ts';
	import { app } from '#lib/session.svelte.ts';
	import { run } from '#lib/ledger.svelte.ts';
	import { message } from '#lib/api.ts';
	import { buzz } from '#lib/haptics.ts';
	import Sheet from '#lib/Sheet.svelte';
	import { ICON_NAMES, ICON_SET } from '#lib/iconSet.ts';
	import { iconOf } from '#lib/catIcons.ts';

	type CatTotal = { category_id: string | null; income_minor: number; expense_minor: number };

	const SECTIONS: { title: string; flows: string[] }[] = [
		{ title: 'Spending', flows: ['expense'] },
		{ title: 'Money in', flows: ['income', 'refund', 'reimbursement'] },
		{ title: 'Money that moves', flows: ['transfer', 'lent', 'borrowed', 'repaid', 'loan_disbursal', 'adjustment'] }
	];

	let totals = $state<Record<string, number>>({});

	$effect(() => {
		void ledger.seq;
		if (app.locked) return;
		api(`/views/overview?month=${thisMonth()}`)
			.then((r) => {
				const t: Record<string, number> = {};
				for (const c of r.month.categories as CatTotal[])
					if (c.category_id) t[c.category_id] = c.expense_minor || c.income_minor;
				totals = t;
			})
			.catch(() => {});
	});

	const live = $derived(ledger.categories.filter((c) => !c.archived));
	const kids = (t: Category) => live.filter((c) => c.parent_id === t.id);
	// Add / edit sheet. `parent` set: a new subcategory of it; `edit` set: change it.
	type Form = { edit: Category | null; parent: Category | null; direction: 'expense' | 'income'; name: string; icon: string };
	let form = $state<Form | null>(null);
	let busy = $state(false);
	let formError = $state('');
	function addTop(direction: 'expense' | 'income') {
		buzz('tap');
		formError = '';
		form = { edit: null, parent: null, direction, name: '', icon: 'tag' };
	}
	function addSub(parent: Category) {
		buzz('tap');
		formError = '';
		form = { edit: null, parent, direction: 'expense', name: '', icon: '' };
	}
	function edit(c: Category) {
		buzz('tap');
		formError = '';
		form = { edit: c, parent: null, direction: 'expense', name: c.name, icon: c.icon ?? '' };
	}
	async function save() {
		if (!form || !form.name.trim()) {
			formError = 'Give it a name.';
			return;
		}
		busy = true;
		formError = '';
		try {
			if (form.edit) await run('category.update', { id: form.edit.id, name: form.name, icon: form.icon }, 'Saved');
			else
				await run(
					'category.create',
					{
						name: form.name,
						...(form.parent ? { parent_id: form.parent.id } : { direction: form.direction }),
						...(form.icon ? { icon: form.icon } : {})
					},
					`${form.name} added`
				);
			buzz('select');
			form = null;
		} catch (e) {
			buzz('warn');
			formError = message(e);
		} finally {
			busy = false;
		}
	}
	async function archive(c: Category) {
		await run('category.archive', { id: c.id, archived: true }, `${c.name} hidden`);
		form = null;
	}

	const sum = (t: Category) => (totals[t.id] ?? 0) + kids(t).reduce((n, k) => n + (totals[k.id] ?? 0), 0);
</script>

<h1>Categories</h1>
<p class="muted lead">
	Every payment gets one. Tap a category or a subcategory to see its payments. To sort payments by who you paid, use
	<a href="/payees">Payees and rules</a>.
</p>

{#each SECTIONS as s (s.title)}
	{@const tops = live.filter((c) => !c.parent_id && s.flows.includes(c.flow))}
	{#if tops.length}
		<div class="sechead">
			<h2>{s.title}</h2>
			{#if s.title === 'Spending'}<button class="link" onclick={() => addTop('expense')}>+ New category</button>{/if}
			{#if s.title === 'Money in'}<button class="link" onclick={() => addTop('income')}>+ New category</button>{/if}
		</div>
		<ul class="tops">
			{#each tops as t (t.id)}
				{@const subs = kids(t)}
				{@const total = sum(t)}
				<li>
					<div class="toprow">
						<a class="top" href="/txns?category={t.id}">
							<CatRing id={t.id} size={44} />
							<span class="name">{t.name}</span>
							{#if total}<span class="amount num">{inr(total, { short: true })}</span>{/if}
						</a>
						<button class="ed" aria-label="Edit {t.name}" onclick={() => edit(t)}
							><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M4 20h4L19 9l-4-4L4 16v4zM13.5 6.5l4 4" /></svg></button
						>
					</div>
					<div class="subs">
						{#each subs as c (c.id)}
							<a class="chip" href="/txns?category={c.id}" oncontextmenu={(e) => (e.preventDefault(), edit(c))}>
								<CatRing id={c.id} size={26} badge={false} />
								<span>{c.name}</span>
							</a>
						{/each}
						{#if s.flows.includes('expense') || s.flows.includes('income')}
							<button class="chip add" onclick={() => addSub(t)} aria-label="Add a subcategory to {t.name}">+ Add</button>
						{/if}
					</div>
				</li>
			{/each}
		</ul>
	{/if}
{/each}

{#if form}
	{@const f = form}
	{@const Preview = f.icon ? ICON_SET[f.icon] : iconOf(f.edit, f.parent?.key)}
	<Sheet
		title={f.edit ? `Edit ${f.edit.name}` : f.parent ? `New subcategory of ${f.parent.name}` : f.direction === 'income' ? 'New money-in category' : 'New spending category'}
		onclose={() => (form = null)}
	>
		<form class="stack" onsubmit={(e) => (e.preventDefault(), save())}>
			<div class="preview">
				<span class="pv"><Preview size={26} strokeWidth={1.8} /></span>
				<input bind:value={f.name} placeholder="Name" maxlength="40" aria-label="Name" />
			</div>
			<p class="muted small">Pick an icon{f.edit?.key || f.parent ? ' (or none, to keep the usual one)' : ''}.</p>
			<div class="grid" role="radiogroup" aria-label="Icon">
				{#if f.edit?.key || f.parent}
					<button type="button" class="ico none" role="radio" aria-checked={!f.icon} onclick={() => (f.icon = '')} aria-label="The usual icon">—</button>
				{/if}
				{#each ICON_NAMES as n (n)}
					{@const I = ICON_SET[n]}
					<button type="button" class="ico" role="radio" aria-checked={f.icon === n} aria-label={n.replaceAll('-', ' ')} onclick={() => ((f.icon = n), buzz('tap'))}
						><I size={22} strokeWidth={1.8} /></button
					>
				{/each}
			</div>
			{#if formError}<p class="err">{formError}</p>{/if}
			<button class="primary" type="submit" disabled={busy}>{f.edit ? 'Save' : 'Add'}</button>
			{#if f.edit}
				<button type="button" class="link danger" onclick={() => archive(f.edit!)}>Hide this category</button>
			{/if}
		</form>
	</Sheet>
{/if}

<style>
	.sechead {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
	}
	.link {
		background: none;
		color: var(--accent-ink);
		min-height: 44px;
		padding: 0;
	}
	.danger {
		color: var(--out);
	}
	.toprow {
		display: flex;
		align-items: center;
	}
	.toprow .top {
		flex: 1;
	}
	.ed {
		background: none;
		min-width: 44px;
		min-height: 44px;
		color: var(--muted);
	}
	.chip.add {
		border: 1px dashed var(--muted);
		background: none;
		padding: 0 var(--s-3);
		color: var(--muted);
	}
	.preview {
		display: flex;
		gap: var(--s-3);
		align-items: center;
	}
	.preview input {
		flex: 1;
	}
	.pv {
		flex: none;
		display: grid;
		place-items: center;
		width: 48px;
		height: 48px;
		border-radius: 50%;
		background: var(--surface);
	}
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(48px, 1fr));
		gap: 6px;
		max-height: 40vh;
		overflow-y: auto;
	}
	.ico {
		display: grid;
		place-items: center;
		min-height: 48px;
		border-radius: 12px;
		background: var(--surface);
		padding: 0;
		border: 2px solid transparent;
	}
	.ico[aria-checked='true'] {
		border-color: var(--accent);
		color: var(--accent-ink);
	}
	.err {
		color: var(--out);
	}
	.lead {
		max-width: 60ch;
	}
	h2 {
		font-size: var(--t-md);
		color: var(--muted);
		margin: var(--s-6) 0 var(--s-1);
	}
	.tops {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.tops > li {
		padding: var(--s-2) 0 var(--s-3);
		border-bottom: 1px solid var(--line);
	}
	.top {
		display: flex;
		align-items: center;
		gap: var(--s-3);
		min-height: 56px;
		color: var(--fg);
		text-decoration: none;
	}
	.top:active {
		background: var(--press);
	}
	.name {
		flex: 1;
		font-size: var(--t-row);
		font-weight: 650;
	}
	.subs {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
		margin-left: 56px;
	}
	.chip {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		min-height: 36px;
		padding: 0 var(--s-3) 0 5px;
		border-radius: 999px;
		background: var(--surface);
		color: var(--fg);
		font-size: var(--t-sm);
		font-weight: 550;
		text-decoration: none;
	}
	.chip:active {
		transform: scale(0.97);
	}
</style>
