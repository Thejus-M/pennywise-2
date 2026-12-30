<script lang="ts">
	import { day, rupees } from '#lib/format.ts';
	// Settings → Rules: "when a payment looks like this, do that". Rules run top to bottom, the first match
	// decides; a category you pick by hand on one payment always stays. The editor shows, before you save,
	// how many payments the rule would match (a read-only preview from the server). A rule is a card
	// that reads "If … Then …"; a tap opens the editor, a sheet, and ⋯ has the rare actions.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { onMount } from 'svelte';
	import { leaveGuard } from '#lib/leave.ts';
	import Ask from '#lib/ui/Ask.svelte';
	import Button from '#lib/ui/Button.svelte';
	import Chip from '#lib/ui/Chip.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Menu from '#lib/ui/Menu.svelte';
	import Sheet from '#lib/ui/Sheet.svelte';
	import Segment from '#lib/ui/Segment.svelte';
	import Skeleton from '#lib/ui/Skeleton.svelte';
	import Switch from '#lib/ui/Switch.svelte';
	import { settings } from '#lib/settings/state.svelte.ts';
	import { store } from '#lib/store.svelte.ts';
	import { p2, command, commandWithId } from '#lib/p2/client.ts';
	import { emptyRule, partsOf, whenText, doText, problem, toBody, toPaise, words, type Rule, type Names } from '#lib/rules/rules.ts';

	type View = { id: string; name: string; position: number; enabled: boolean; rule: Rule; matches: number; broken?: boolean; hidden?: boolean };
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
			cats = c.categories ?? [];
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
		if (!letGo()) return;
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
	}
	// The draft with what was typed in the text boxes (no state is changed here).
	const current = $derived<Rule>({
		cond: { ...draft.cond, payee_contains: words(payeeText), text_contains: words(narrText), amount_min: toPaise(minText), amount_max: toPaise(maxText) },
		act: draft.act
	});
	/** The ×, Back or the scrim: a rule with changes needs a second one. */
	const close = () => { if (letGo()) editing = null; };
	const nameOf = (id: string | null) => cats.find((c) => c.id === id)?.name ?? '';
	/** The category of a rule as the category icon needs it. */
	const catOf = (rule: Rule) => {
		const c = cats.find((x) => x.id === rule.act.category_id);
		return c?.parent_id ? { category: nameOf(c.parent_id), sub: c.name as string } : { category: (c?.name as string) ?? '', sub: '' };
	};
	const gist = (rule: Rule) => (rule.act.category_id ? catOf(rule).sub || catOf(rule).category : doText(rule.act, names));
	/** What the rule does, one part for each thing. */
	const thenOf = (a: Rule['act']) => [a.category_id ? names.categories[a.category_id] : '', upper(doText({ ...a, category_id: null }, names))].filter(Boolean);
	const upper = (t: string) => t.charAt(0).toUpperCase() + t.slice(1);
	const dirty = $derived(editing !== null && JSON.stringify([name, current, scope]) !== opened);
	const letGo = leaveGuard(() => dirty, 'This rule is not saved. Do it again to go on without it.', 'rule');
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
	/** "New payments only" ends: the rule stays as it is and works on all payments. */
	async function openToOld(r: View) {
		busy = true;
		try {
			const cmd = await commandWithId('rule.update', { id: r.id, ...toBody(r.rule, r.name), from_now: false });
			await load();
			await store.refresh(true);
			const n = (rules.find((x) => x.id === r.id)?.matches ?? r.matches) - r.matches;
			store.toast(n > 0 ? `${n} old ${n === 1 ? 'payment follows' : 'payments follow'} the rule now.` : 'The rule works on all payments. No old payment fits.', 'credit', undefined, 'rule', () => void act('undo', { target: cmd }));
		} catch (e) {
			store.toast(`Could not save: ${(e as Error).message}`, 'debit');
		} finally {
			busy = false;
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
	// A hidden category is offered only to the rule that has it.
	const catOptions = $derived(cats.filter((c) => (!c.archived || c.id === draft.act.category_id) && (draft.cond.direction === 'in' ? c.flow !== 'expense' : draft.cond.direction === 'out' ? c.flow !== 'income' : true)));
</script>

<div class="top" id="add-rule">
	<p class="help">{rules.length > 1 ? 'The first rule that fits a payment decides, from the top. ' : ''}A category that you set by hand always stays.</p>
	{#if !loading && !failed && rules.length}<Button small icon="plus" onclick={() => open()}>Add</Button>{/if}
</div>
{#if loading}
	<Skeleton kind="rows" rows={3} />
{:else if failed}
	<EmptyState error title="Your rules did not load" text="They still work on the server."><Button onclick={load}>Try again</Button></EmptyState>
{:else if !rules.length}
	<EmptyState title="No rules yet" text="A rule can give every salary, rent or gift its category by itself."><Button kind="main" icon="plus" onclick={() => open()}>Add a rule</Button></EmptyState>
{:else}
	{#if rules.length > 8}<input type="search" bind:value={find} placeholder="Find a rule" aria-label="Find a rule" />{/if}
	<ol>
		{#each shownRules as { r, i } (r.id)}
			{@const c = catOf(r.rule)}
			<li class:off={!r.enabled} class:lost={r.broken}>
				<div class="head">
					<button type="button" class="open" aria-label="Change {r.name}" onclick={() => open(r)}>
						{#if c.category}<CatAvatar category={c.category} sub={c.sub} amount={r.rule.cond.direction === 'in' ? 1 : -1} size={44} badge={false} />
						{:else}<span class="ic"><Icon name={r.rule.act.trip_id ? 'plane' : 'check'} size={20} /></span>{/if}
						<span class="txt"><b>{r.name}</b><span class="sub">{r.enabled ? `${r.matches} ${r.matches === 1 ? 'payment' : 'payments'}` : 'Off'}</span></span>
					</button>
					<Switch bare label="{r.name} is on" checked={r.enabled} onchange={(on) => act('rule.enable', { id: r.id, enabled: on })} />
					<Menu label="More for {r.name}" items={[
						{ icon: 'pencil', label: 'Change', run: () => open(r) },
						...(r.rule.cond.added_after ? [{ icon: 'clock' as const, label: 'Use on old payments too', disabled: busy || store.offline, run: () => void openToOld(r) }] : []),
						...(i > 0 ? [{ icon: 'up' as const, label: 'Move up', run: () => void act('rule.move', { id: r.id, by: -1 }) }] : []),
						...(i < rules.length - 1 ? [{ icon: 'down' as const, label: 'Move down', run: () => void act('rule.move', { id: r.id, by: 1 }) }] : []),
						{ icon: 'trash', label: 'Remove', danger: true, run: () => void remove(r.id) }
					]} />
				</div>
				<button type="button" class="say" tabindex="-1" aria-label="Change {r.name}: what it does" onclick={() => open(r)}>
					<span class="lab">If</span>
					<span class="chips">{#each partsOf(r.rule.cond, names) as p (p)}<span class="chip">{p}</span>{:else}<span class="chip">Any payment</span>{/each}</span>
					<span class="lab">Then</span>
					<span class="chips">{#if r.broken}<span class="chip gone">Its category was removed. Choose another one.</span>{:else}{#each thenOf(r.rule.act) as p (p)}<span class="chip then">{p}</span>{/each}{/if}</span>
				</button>
				{#if r.hidden && !r.broken}<p class="help">This category is hidden. The rule still puts payments in it.</p>{/if}
			</li>
		{:else}
			<li class="help none">No rule has these words.</li>
		{/each}
	</ol>
{/if}

{#if editing !== null}
	<Sheet title={editing === 'new' ? 'New rule' : 'Change the rule'} sub={why ? '' : gist(current) ? `Then: ${gist(current)}` : ''} size={560} onclose={close}>
		{@render editor()}
		{#snippet foot()}<Ask text="Your changes are lost." when={dirty} onyes={() => (editing = null)}><Button kind="quiet" onclick={() => (editing = null)}>Cancel</Button></Ask><Button type="submit" form="rule-form" kind="main" {busy} disabled={!!why || store.offline}>Save the rule</Button>{/snippet}
	</Sheet>
{/if}

{#snippet editor()}
	<form class="edit" id="rule-form" onsubmit={(e) => (e.preventDefault(), save(scope === 'new'))}>
		<label class="field">Name of the rule<input bind:value={name} placeholder="Gifts from Ravi" maxlength="80" /></label>

		<section><h3>If a payment</h3>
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
		</section>

		<section><h3>Then</h3>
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
		</section>

		<section><h3>Works on</h3>
		<Segment label="Works on" value={scope} onpick={(v) => (scope = v)} options={[{ id: 'all', label: 'All payments' }, { id: 'new', label: 'New payments only' }]} />
		</section>

		<div class="foot">
			<p class="prev" aria-live="polite">
				{#if why}{why}
				{:else if preview}<span><b>{preview.matches}</b> {preview.matches === 1 ? 'payment fits' : 'payments fit'}{preview.protected ? ` · ${preview.protected} keep your own pick` : ''}</span>
					{#each preview.examples as x (x.txn_id)}<span class="ex">{day(x.booked_on)} · {x.text.slice(0, 40)} · {rupees(x.amount_minor / 100)}</span>{/each}
				{:else}Checking…{/if}
			</p>
		</div>
	</form>
{/snippet}

<style>
	.top { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
	.help { margin: 0; color: var(--dim-2); font-size: 13px; line-height: 1.5; }
	ol { list-style: none; margin: 8px 0 0; padding: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 340px), 1fr)); gap: 12px; }
	li { display: grid; align-content: start; gap: 12px; min-width: 0; padding: 14px; border-radius: var(--r-xl); background: var(--surface); }
	.none { grid-column: 1 / -1; }
	.head { display: flex; align-items: center; gap: 8px; min-width: 0; }
	.open { flex: 1; min-width: 0; display: flex; align-items: center; gap: 14px; min-height: 48px; border-radius: var(--r-lg); color: var(--fg); text-align: left; }
	.ic { flex: none; display: grid; place-items: center; width: 44px; height: 44px; border-radius: 50%; background: var(--chip); color: var(--dim-1); }
	.txt { flex: 1; min-width: 0; display: grid; gap: 2px; }
	.txt b { font-size: 16px; font-weight: 600; line-height: 22px; overflow-wrap: anywhere; }
	.sub { color: var(--dim-2); font-size: 14px; line-height: 20px; font-variant-numeric: tabular-nums; }
	.say { display: grid; grid-template-columns: 38px minmax(0, 1fr); gap: 10px 8px; align-items: start; width: 100%; padding: 12px; border-radius: var(--r-lg); background: var(--chip); color: var(--fg); text-align: left; transition: background-color 120ms var(--ease); }
	.say:active { background: var(--fill-pressed); }
	@media (hover: hover) { .say:hover { background: var(--fill-hover); } }
	.lab { color: var(--dim-2); font-size: 13px; font-weight: 600; line-height: 28px; }
	.chips { display: flex; flex-wrap: wrap; gap: 6px; min-width: 0; }
	.chip { min-width: 0; padding: 4px 11px; border-radius: 14px; background: var(--surface); font-size: 14px; line-height: 20px; overflow-wrap: anywhere; }
	.chip.then { background: var(--accent-container); color: var(--accent-text); font-weight: 600; }
	.chip.gone { background: var(--debit-container); color: var(--debit); }
	.off .open :global(> :first-child), .off b, .off .say { opacity: 0.55; }

	/* The sheet lies outside the settings page, so the form brings its own fields. */
	.edit { display: grid; gap: 14px; }
	.edit section { display: grid; gap: 12px; padding: 14px; border-radius: var(--r-xl); background: var(--surface); }
	.edit h3 { margin: 0; font-size: 15px; font-weight: 700; }
	.edit section > :global(.seg) { justify-self: start; }
	.field { display: grid; gap: 6px; color: var(--dim-1); font-size: 13px; font-weight: 600; min-width: 0; }
	.field input, .field select { width: 100%; min-width: 0; min-height: 44px; padding: 0 12px; border: 1px solid var(--border-normal); border-radius: var(--r-md); background: var(--chip); color: var(--fg); font: inherit; font-size: 16px; font-weight: 500; }
	.field input::placeholder { color: var(--dim-4); }
	.buttons { display: flex; flex-wrap: wrap; gap: 8px; }
	.two { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
	summary { min-height: 32px; font-size: 13px; line-height: 1.6; font-weight: 600; cursor: pointer; }
	details > :global(* + *) { margin-top: 8px; }
	.foot { padding-top: 12px; border-top: 1px solid var(--sep); }
	.prev { margin: 0; display: grid; gap: 2px; font-size: 14px; }
	.ex { font-size: 13px; color: var(--dim-2); overflow-wrap: anywhere; }
</style>
