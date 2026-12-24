<script lang="ts">
	import { day, rupees } from '#lib/format.ts';
	// Settings → Rules: "when a payment looks like this, do that". Rules run top to bottom, the first match
	// decides; a category you pick by hand on one payment always stays. The editor shows, before you save,
	// how many payments the rule would match (a read-only preview from the server).
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { onMount, tick } from 'svelte';
	import { beforeNavigate } from '$app/navigation';
	import Ask from '#lib/ui/Ask.svelte';
	import Button from '#lib/ui/Button.svelte';
	import Chip from '#lib/ui/Chip.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import Menu from '#lib/ui/Menu.svelte';
	import Segment from '#lib/ui/Segment.svelte';
	import Skeleton from '#lib/ui/Skeleton.svelte';
	import Switch from '#lib/ui/Switch.svelte';
	import { settings } from '#lib/settings/state.svelte.ts';
	import { store } from '#lib/store.svelte.ts';
	import { p2, command, commandWithId } from '#lib/p2/client.ts';
	import { emptyRule, whenText, doText, problem, toBody, toPaise, words, type Rule, type Names } from '#lib/rules/rules.ts';

	type View = { id: string; name: string; position: number; enabled: boolean; rule: Rule; matches: number };
	let rules = $state<View[]>([]);
	let accounts = $state<any[]>([]);
	let cats = $state<any[]>([]);
	let trips = $state<any[]>([]);
	let loading = $state(true);
	let failed = $state(false);
	let find = $state('');
	let scope = $state<'all' | 'new'>('all');
	let opened = ''; // the draft as it was when the editor opened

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
			// The server leaves empty fields out.
			rules = r.rules.map((x: View) => ({ ...x, rule: { cond: { ...emptyRule().cond, ...x.rule.cond }, act: { ...emptyRule().act, ...x.rule.act } } }));
			settings.setRules(rules);
			failed = false;
			accounts = (a.accounts ?? []).filter((x: any) => !x.archived);
			cats = (c.categories ?? []).filter((x: any) => !x.archived);
			trips = t.trips ?? [];
		} catch {
			failed = !rules.length;
		} finally {
			loading = false;
		}
	}
	onMount(load);

	/** Another rule while this one has changes: the first tap only says so. */
	function open(v?: View) {
		if (dirty && !letGo()) return;
		editing = v ? v.id : 'new';
		name = v?.name ?? '';
		draft = v ? (JSON.parse(JSON.stringify(v.rule)) as Rule) : emptyRule();
		payeeText = draft.cond.payee_contains.join(', ');
		narrText = draft.cond.text_contains.join(', ');
		minText = draft.cond.amount_min != null ? String(draft.cond.amount_min / 100) : '';
		maxText = draft.cond.amount_max != null ? String(draft.cond.amount_max / 100) : '';
		preview = null;
		scope = v?.rule.cond.added_after ? 'new' : 'all';
		opened = JSON.stringify([name, current, scope]);
		tick().then(() => {
			form?.scrollIntoView({ block: 'nearest' });
			form?.querySelector('input')?.focus();
		});
	}
	// The draft with what was typed in the text boxes (no state is changed here).
	const current = $derived<Rule>({
		cond: { ...draft.cond, payee_contains: words(payeeText), text_contains: words(narrText), amount_min: toPaise(minText), amount_max: toPaise(maxText) },
		act: draft.act
	});
	let form = $state<HTMLFormElement>();
	const dirty = $derived(editing !== null && JSON.stringify([name, current, scope]) !== opened);
	// Leaving throws the draft away: the first try only says so.
	let warned = 0;
	function letGo() {
		if (Date.now() - warned < 6000) {
			warned = 0;
			return true;
		}
		warned = Date.now();
		store.toast('This rule is not saved. Do it again to go on without it.', 'debit', undefined, 'rule');
		return false;
	}
	beforeNavigate((nav) => {
		if (dirty && (nav.willUnload || !letGo())) nav.cancel();
	}); // leaving the app: the browser asks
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
	async function act(c: string, args: any) {
		try {
			await command(c, args);
			await load();
			await store.refresh(true);
		} catch (e) {
			store.toast((e as Error).message, 'debit');
		}
	}
	async function remove(id: string) {
		try {
			const cmd = await commandWithId('rule.remove', { id });
			await load();
			await store.refresh(true);
			store.toast('Rule removed.', '', undefined, 'rule', () => void act('undo', { target: cmd }));
		} catch (e) {
			store.toast((e as Error).message, 'debit');
		}
	}
	const shownRules = $derived(rules.map((r, i) => ({ r, i })).filter(({ r }) => !find.trim() || `${r.name} ${whenText(r.rule.cond, names)} ${doText(r.rule.act, names)}`.toLowerCase().includes(find.trim().toLowerCase())));
	const more = $derived(draft.cond.account_ids.length > 0 || draft.cond.no_note);
	const toggleAcc = (id: string) => {
		const s = new Set(draft.cond.account_ids);
		if (s.has(id)) s.delete(id);
		else s.add(id);
		draft.cond.account_ids = [...s];
	};
	const catOptions = $derived(cats.filter((c) => (draft.cond.direction === 'in' ? c.flow !== 'expense' : draft.cond.direction === 'out' ? c.flow !== 'income' : true)));
</script>

<section class="card">
	<p class="help">Say what a payment looks like, and what to do with it. The first rule that fits decides. A category that you set by hand on one payment always stays.</p>
	{#if loading}
		<Skeleton kind="rows" rows={3} />
	{:else if failed}
		<EmptyState error title="Your rules did not load" text="They still work on the server."><Button onclick={load}>Try again</Button></EmptyState>
	{:else}
		{#if rules.length > 8}<input type="search" bind:value={find} placeholder="Find a rule" aria-label="Find a rule" />{/if}
		{#if rules.length}
			<ol>
				{#each shownRules as { r, i } (r.id)}
					<li>
						{#if editing === r.id}
							{@render editor()}
						{:else}
							<div class="rule" class:off={!r.enabled}>
								<span class="no">{i + 1}</span>
								<button class="txt" onclick={() => open(r)} aria-label="Edit {r.name}">
									<b>{r.name}</b>
									<span>{whenText(r.rule.cond, names) || 'Any payment'}: {doText(r.rule.act, names)}</span>
									<span>{r.enabled ? `${r.matches} ${r.matches === 1 ? 'payment' : 'payments'}` : 'Off'}{r.rule.cond.added_after ? ' · new payments only' : ''}</span>
								</button>
								<Switch bare label="{r.name}, on or off" checked={r.enabled} onchange={(on) => act('rule.enable', { id: r.id, enabled: on })} />
								<Menu label="More for {r.name}" items={[
									{ icon: 'pencil', label: 'Edit', run: () => open(r) },
									{ icon: 'up', label: 'Move up', disabled: i === 0, run: () => act('rule.move', { id: r.id, by: -1 }) },
									{ icon: 'down', label: 'Move down', disabled: i === rules.length - 1, run: () => act('rule.move', { id: r.id, by: 1 }) },
									{ icon: 'trash', label: 'Remove', danger: true, run: () => remove(r.id) }
								]} />
							</div>
						{/if}
					</li>
				{:else}
					<li class="help">No rule has these words.</li>
				{/each}
			</ol>
		{:else if editing === null}
			<EmptyState title="No rules yet" text="A rule can give every salary, rent or gift its category by itself." />
		{/if}
		<div id="add-rule">
			{#if editing === 'new'}{@render editor()}
			{:else if editing === null}<Button kind={rules.length ? 'normal' : 'main'} icon="plus" onclick={() => open()}>Add a rule</Button>{/if}
		</div>
	{/if}
</section>

{#snippet editor()}
	<form class="edit" bind:this={form} onsubmit={(e) => (e.preventDefault(), save(scope === 'new'))}>
		<label class="field">Name of the rule<input bind:value={name} placeholder="Gifts from Ravi" maxlength="80" /></label>

		<h3>When a payment</h3>
		<label class="field">is from or to (any of these words)<input bind:value={payeeText} placeholder="Ravi, Asha" /></label>
		<label class="field">has in the bank text (any of these words)<input bind:value={narrText} placeholder="salary, rent" /></label>
		<Segment label="Direction" value={draft.cond.direction ?? 'any'} onpick={(v) => (draft.cond.direction = v === 'any' ? null : v)} options={[{ id: 'any', label: 'Any' }, { id: 'in', label: 'Money in' }, { id: 'out', label: 'Money out' }]} />
		<div class="two">
			<label class="field">At least ₹<input inputmode="decimal" bind:value={minText} placeholder="0" /></label>
			<label class="field">At most ₹<input inputmode="decimal" bind:value={maxText} placeholder="any" /></label>
		</div>
		<details open={more}>
			<summary>More conditions</summary>
			<div class="buttons" role="group" aria-label="Accounts">
				{#each accounts as a (a.id)}<Chip active={draft.cond.account_ids.includes(a.id)} onclick={() => toggleAcc(a.id)}>{names.accounts[a.id]}</Chip>{/each}
			</div>
			<p class="help">No account chosen: any account.</p>
			<Switch label="Has no note" hint="You wrote none, and the bank text has no remark." checked={draft.cond.no_note} onchange={(on) => (draft.cond.no_note = on)} />
		</details>

		<h3>Then</h3>
		<label class="field">Set the category
			<select bind:value={draft.act.category_id}>
				<option value={null}>Leave as it is</option>
				{#each catOptions as c (c.id)}<option value={c.id}>{names.categories[c.id]}</option>{/each}
			</select>
		</label>
		<label class="field">Add to a trip
			<select bind:value={draft.act.trip_id}>
				<option value={null}>No trip</option>
				{#each trips as t (t.id)}<option value={t.id}>{t.name}</option>{/each}
			</select>
		</label>
		<Switch label="Mark as reviewed" hint="It does not wait for your review." checked={draft.act.reviewed} onchange={(on) => (draft.act.reviewed = on)} />

		<h3>Works on</h3>
		<Segment label="Works on" value={scope} onpick={(v) => (scope = v)} options={[{ id: 'all', label: 'All payments' }, { id: 'new', label: 'New payments only' }]} />

		<div class="foot">
			<p class="prev" aria-live="polite">
				{#if why}{why}
				{:else if preview}<span><b>{preview.matches}</b> {preview.matches === 1 ? 'payment fits' : 'payments fit'}{preview.protected ? ` · ${preview.protected} keep your own pick` : ''}</span>
					{#each preview.examples as x (x.txn_id)}<span class="ex">{day(x.booked_on)} · {x.text.slice(0, 40)} · {rupees(x.amount_minor / 100)}</span>{/each}
				{:else}Checking…{/if}
			</p>
			<span class="buttons">
				<Button type="submit" kind="main" {busy} disabled={!!why}>Save the rule</Button>
				<Ask text="Leave without saving?" yes="Leave" no="Keep editing" onyes={() => (editing = null)}>{#snippet children(ask)}<Button kind="quiet" onclick={() => (dirty ? ask() : (editing = null))}>Cancel</Button>{/snippet}</Ask>
			</span>
		</div>
	</form>
{/snippet}

<style>
	ol { list-style: none; margin: 0; padding: 0; display: grid; }
	li + li { border-top: 1px solid var(--sep); }
	.rule { display: flex; align-items: center; gap: 10px; min-height: 64px; padding: 8px 0; }
	.no { flex: none; width: 18px; font-size: 13px; color: var(--dim-2); text-align: right; }
	.txt { flex: 1; min-width: 0; display: grid; gap: 2px; min-height: 44px; align-content: center; text-align: left; overflow-wrap: anywhere; }
	.txt b { font-size: 14px; font-weight: 600; }
	.txt span { font-size: 13px; line-height: 1.4; color: var(--dim-2); }
	.off b { color: var(--dim-2); }
	.edit { display: grid; gap: 12px; padding: 12px 0; scroll-margin-top: 64px; }
	.edit h3 { margin-top: 8px; }
	.edit > :global(.seg) { justify-self: start; }
	.two { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
	summary { min-height: 32px; font-size: 13px; line-height: 1.6; font-weight: 600; cursor: pointer; }
	details > :global(* + *) { margin-top: 8px; }
	.foot { display: grid; gap: 12px; padding-top: 12px; border-top: 1px solid var(--sep); }
	.prev { margin: 0; display: grid; gap: 2px; font-size: 14px; }
	.ex { font-size: 13px; color: var(--dim-2); overflow-wrap: anywhere; }
</style>
