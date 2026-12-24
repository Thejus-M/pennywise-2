<script lang="ts">
	// Settings → Rules: "when a payment looks like this, do that". Rules run top to bottom, the first match
	// decides; a category you pick by hand on one payment always stays. The editor shows, before you save,
	// how many payments the rule would match (a read-only preview from the server).
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { onMount } from 'svelte';
	import { store } from '#lib/store.svelte.ts';
	import { p2, command } from '#lib/p2/client.ts';
	import { press } from '#lib/motion.ts';
	import { emptyRule, whenText, doText, problem, toBody, toPaise, words, type Rule, type Names } from '#lib/rules/rules.ts';

	type View = { id: string; name: string; position: number; enabled: boolean; rule: Rule; matches: number };
	let rules = $state<View[]>([]);
	let accounts = $state<any[]>([]);
	let cats = $state<any[]>([]);
	let trips = $state<any[]>([]);
	let loading = $state(true);

	let editing = $state<string | 'new' | null>(null);
	let name = $state('');
	let draft = $state<Rule>(emptyRule());
	let payeeText = $state('');
	let narrText = $state('');
	let minText = $state('');
	let maxText = $state('');
	let preview = $state<{ matches: number; protected: number; examples: any[] } | null>(null);
	let busy = $state(false);

	const names = $derived<Names>({
		accounts: Object.fromEntries(accounts.map((a) => [a.id, `${a.institution || a.name}${a.last4 ? ' ••' + a.last4 : ''}`])),
		categories: Object.fromEntries(cats.map((c) => [c.id, c.parent_id ? `${cats.find((p) => p.id === c.parent_id)?.name ?? ''} › ${c.name}` : c.name])),
		trips: Object.fromEntries(trips.map((t) => [t.id, t.name]))
	});

	async function load() {
		try {
			const [r, a, c, t] = await Promise.all([p2<any>('/views/rules'), p2<any>('/views/accounts'), p2<any>('/views/categories'), p2<any>('/views/trips')]);
			rules = r.rules;
			accounts = (a.accounts ?? []).filter((x: any) => !x.archived);
			cats = (c.categories ?? []).filter((x: any) => !x.archived);
			trips = t.trips ?? [];
		} catch (e) {
			if (!store.offline) store.toast(`Could not load rules: ${(e as Error).message}`, 'debit');
		} finally {
			loading = false;
		}
	}
	onMount(load);

	function open(v?: View) {
		editing = v ? v.id : 'new';
		name = v?.name ?? '';
		draft = v ? (JSON.parse(JSON.stringify(v.rule)) as Rule) : emptyRule();
		// the server leaves empty fields out: fill the draft's lists
		draft = { cond: { ...emptyRule().cond, ...draft.cond }, act: { ...emptyRule().act, ...draft.act } };
		payeeText = draft.cond.payee_contains.join(', ');
		narrText = draft.cond.text_contains.join(', ');
		minText = draft.cond.amount_min != null ? String(draft.cond.amount_min / 100) : '';
		maxText = draft.cond.amount_max != null ? String(draft.cond.amount_max / 100) : '';
		preview = null;
	}
	// The draft with what was typed in the text boxes (no state is changed here).
	const current = $derived<Rule>({
		cond: { ...draft.cond, payee_contains: words(payeeText), text_contains: words(narrText), amount_min: toPaise(minText), amount_max: toPaise(maxText) },
		act: draft.act
	});
	const why = $derived(problem(current, name));

	// The preview follows the draft after a short pause.
	let timer: ReturnType<typeof setTimeout> | undefined;
	$effect(() => {
		const rule = current;
		if (editing === null) return;
		clearTimeout(timer);
		timer = setTimeout(async () => {
			if (problem(rule, name || 'x')) {
				preview = null;
				return;
			}
			const b = toBody(rule, name || 'x');
			try {
				preview = await p2('/views/rules/preview', { body: { cond: b.cond, act: b.act } });
			} catch {
				preview = null;
			}
		}, 350);
	});

	// Always asked on save: all payments (old ones too), or only payments saved from now on.
	async function save(fromNow: boolean) {
		if (why) return;
		busy = true;
		try {
			const b = { ...toBody(current, name), from_now: fromNow };
			if (editing === 'new') await command('rule.add', b);
			else await command('rule.update', { id: editing, ...b });
			editing = null;
			await load();
			await store.refresh(true);
			store.toast(fromNow ? 'Rule saved for new payments from now on.' : 'Rule saved. All payments follow it now.', 'credit');
		} catch (e) {
			store.toast(`Could not save: ${(e as Error).message}`, 'debit');
		} finally {
			busy = false;
		}
	}
	async function act(c: string, args: any, msg = '') {
		try {
			await command(c, args);
			await load();
			await store.refresh(true);
			if (msg) store.toast(msg);
		} catch (e) {
			store.toast((e as Error).message, 'debit');
		}
	}
	const toggleAcc = (id: string) => {
		const s = new Set(draft.cond.account_ids);
		if (s.has(id)) s.delete(id);
		else s.add(id);
		draft.cond.account_ids = [...s];
	};
	const catOptions = $derived(cats.filter((c) => (draft.cond.direction === 'in' ? c.flow !== 'expense' : draft.cond.direction === 'out' ? c.flow !== 'income' : true)));
</script>

<h2 class="title">Rules</h2>
<p class="cap dim1">Say when a payment looks a certain way, and what to do with it. Rules run from the top; the first match decides. A category you set by hand on one payment always stays.</p>

{#if loading}
	<p class="cap dim1">Loading…</p>
{:else}
	{#each rules as r, i (r.id)}
		<div class="rule" class:off={!r.enabled}>
			<div class="txt">
				<b>{r.name}</b>
				<span class="cap dim1">When {whenText(r.rule.cond, names) || '…'}</span>
				<span class="cap">Then {doText(r.rule.act, names)}</span>
				<span class="cap dim1">{r.rule.cond.added_after ? 'New payments only' : 'All payments'} · {r.enabled ? `decides ${r.matches} now` : 'switched off'}</span>
			</div>
			<div class="ctl">
				<button class="cbtn" use:press aria-label="Move up" disabled={i === 0} onclick={() => act('rule.move', { id: r.id, by: -1 })}>↑</button>
				<button class="cbtn" use:press aria-label="Move down" disabled={i === rules.length - 1} onclick={() => act('rule.move', { id: r.id, by: 1 })}>↓</button>
				<button class="cbtn" use:press onclick={() => act('rule.enable', { id: r.id, enabled: !r.enabled })}>{r.enabled ? 'Off' : 'On'}</button>
				<button class="cbtn" use:press onclick={() => open(r)}>Edit</button>
				<button class="cbtn" use:press onclick={() => act('rule.remove', { id: r.id }, 'Rule removed. Undo is in Activity.')}>Remove</button>
			</div>
		</div>
	{:else}
		<p class="cap dim1">No rules yet.</p>
	{/each}
{/if}

{#if editing === null}
	<span class="buttons"><button class="cbtn" use:press onclick={() => open()}>Add a rule</button></span>
{:else}
	<form class="edit" onsubmit={(e) => e.preventDefault()}>
		<label>Name<input bind:value={name} placeholder="Gifts from Ravi" maxlength="80" /></label>

		<h3>When a payment…</h3>
		<div class="chips" role="group" aria-label="Accounts">
			{#each accounts as a (a.id)}
				<button type="button" class="chip" class:on={draft.cond.account_ids.includes(a.id)} onclick={() => toggleAcc(a.id)}>{names.accounts[a.id]}</button>
			{/each}
		</div>
		<span class="cap dim1">No account chosen: any account.</span>
		<div class="chips" role="group" aria-label="Direction">
			{#each [[null, 'Any'], ['in', 'Money in'], ['out', 'Money out']] as [v, l] (l)}
				<button type="button" class="chip" class:on={draft.cond.direction === v} onclick={() => (draft.cond.direction = v as any)}>{l}</button>
			{/each}
		</div>
		<div class="chips" role="group" aria-label="Note">
			<button type="button" class="chip" class:on={draft.cond.no_note} onclick={() => (draft.cond.no_note = !draft.cond.no_note)}>Has no note</button>
		</div>
		<span class="cap dim1">No note: you wrote none and the bank text has no remark.</span>
		<label>From / to (name has any of these words)<input bind:value={payeeText} placeholder="Ravi, Asha" /></label>
		<label>Narration has any of these words<input bind:value={narrText} placeholder="salary, rent" /></label>
		<div class="two">
			<label>At least ₹<input inputmode="decimal" bind:value={minText} placeholder="0" /></label>
			<label>At most ₹<input inputmode="decimal" bind:value={maxText} placeholder="any" /></label>
		</div>

		<h3>Then…</h3>
		<label>Set category
			<select bind:value={draft.act.category_id}>
				<option value={null}>Leave as it is</option>
				{#each catOptions as c (c.id)}<option value={c.id}>{names.categories[c.id]}</option>{/each}
			</select>
		</label>
		<label>Add to a trip
			<select bind:value={draft.act.trip_id}>
				<option value={null}>No trip</option>
				{#each trips as t (t.id)}<option value={t.id}>{t.name}</option>{/each}
			</select>
		</label>
		<label class="check"><input type="checkbox" bind:checked={draft.act.reviewed} /> Mark as reviewed (skip the review queue)</label>

		<p class="prev" aria-live="polite">
			{#if why}<span class="dim1">{why}</span>
			{:else if preview}
				<b>{preview.matches}</b> payment{preview.matches === 1 ? '' : 's'} match{preview.matches === 1 ? 'es' : ''}{preview.protected ? `; ${preview.protected} keep your own pick` : ''}.
				{#each preview.examples as x (x.txn_id)}<span class="ex">{x.booked_on} · {x.text.slice(0, 40)} · ₹{(Math.abs(x.amount_minor) / 100).toLocaleString('en-IN', { minimumFractionDigits: 2 })}</span>{/each}
			{:else}<span class="dim1">Checking…</span>{/if}
		</p>
		<div class="buttons">
			<button class="cbtn" type="button" use:press onclick={() => (editing = null)}>Cancel</button>
		</div>
		<p class="ask">Where should this rule work?</p>
		<div class="scope">
			<button class="cbtn primary" type="button" use:press disabled={busy || !!why} onclick={() => save(false)}>
				All payments<small>Old ones too, now</small>
			</button>
			<button class="cbtn primary" type="button" use:press disabled={busy || !!why} onclick={() => save(true)}>
				New payments only<small>From now on</small>
			</button>
		</div>
	</form>
{/if}

<style>
	.title {
		margin: 0 0 4px;
		font-size: 15px;
		font-weight: 700;
	}
	h3 {
		margin: 14px 0 6px;
		font-size: 13px;
		color: var(--dim-2);
	}
	.rule {
		display: grid;
		gap: 8px;
		padding: 10px 0;
		border-top: 1px solid var(--sep);
	}
	.rule.off .txt {
		opacity: 0.55;
	}
	.txt {
		display: grid;
		gap: 2px;
		overflow-wrap: anywhere;
	}
	.ctl {
		display: flex;
		gap: 6px;
		flex-wrap: wrap;
	}
	.cbtn {
		min-height: 40px;
		padding: 0 14px;
		border: 0;
		border-radius: var(--r-lg, 12px);
		font: inherit;
		font-size: 13px;
		font-weight: 700;
		color: inherit;
		background: var(--chip);
		cursor: pointer;
	}
	.cbtn:disabled {
		opacity: 0.4;
	}
	.cbtn.primary {
		background: var(--accent);
		color: var(--on-accent, #fff);
	}
	.buttons {
		display: flex;
		gap: 8px;
		margin-top: 10px;
	}
	.edit {
		display: grid;
		gap: 10px;
		margin-top: 12px;
		padding-top: 10px;
		border-top: 1px solid var(--sep);
	}
	label {
		display: grid;
		gap: 4px;
		font-size: 13px;
	}
	label.check {
		display: flex;
		gap: 8px;
		align-items: center;
	}
	input:not([type='checkbox']),
	select {
		min-height: 44px;
		padding: 0 12px;
		border: 1px solid var(--sep);
		border-radius: var(--r-md, 10px);
		background: var(--surface);
		color: inherit;
		font: inherit;
		font-size: 15px;
	}
	.two {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 10px;
	}
	.chips {
		display: flex;
		gap: 6px;
		flex-wrap: wrap;
	}
	.chip {
		min-height: 40px;
		padding: 0 14px;
		border: 1px solid var(--sep);
		border-radius: 999px;
		background: transparent;
		color: inherit;
		font: inherit;
		font-size: 13px;
		cursor: pointer;
	}
	.chip.on {
		background: var(--accent);
		border-color: var(--accent);
		color: var(--on-accent, #fff);
	}
	.ask {
		margin: 6px 0 0;
		font-size: 13px;
		font-weight: 700;
	}
	.scope {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 8px;
	}
	.scope .cbtn {
		display: grid;
		gap: 2px;
		min-height: 52px;
		padding: 6px 10px;
		text-align: center;
	}
	.scope small {
		font-weight: 500;
		font-size: 11px;
		opacity: 0.85;
	}
	.prev {
		margin: 4px 0 0;
		display: grid;
		gap: 2px;
		font-size: 14px;
	}
	.ex {
		font-size: 12px;
		color: var(--dim-2);
	}
</style>
