<script lang="ts">
	// Add a recurring payment from a payment or from a payee that comes back, or change one.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import DayInput from '#lib/ui/DayInput.svelte';
	import { untrack } from 'svelte';
	import Button from '#lib/ui/Button.svelte';
	import Sheet from '#lib/ui/Sheet.svelte';
	import { store, M } from '#lib/store.svelte.ts';
	import { parseAmount } from '#lib/receipts/bill-lines.ts';
	import { EVERY } from './words.ts';
	import BankMark from '#lib/ui/BankMark.svelte';

	let { series = null, found = null, txn = null, onclose }: { series?: any; found?: any; txn?: any; onclose: () => void } = $props();
	// The form is about what it was opened with; a refresh behind it does not change what is typed.
	const from = untrack(() => series ?? found);
	const pay = untrack(() => txn);
	const out = from ? from.out : pay.amount < 0;
	let name = $state<string>(from ? from.name : M.transactionDisplayName(pay, store.merchantNames));
	let amount = $state(String(from ? from.amount : Math.abs(pay.amount)));
	let cadence = $state<string>(from ? from.cadence : 'monthly');
	let start = $state<string>(from ? from.p2.start_on : pay.date);
	// Which account pays it, and a payment of it: the app then finds the others by that payee.
	let acct = $state<string>(from?.p2?.account_id ?? pay?.accountId ?? '');
	let link = $state<string>(pay?.id ?? '');
	const accounts = $derived([
		...store.balances.map((a: any) => ({ id: a.accountId, bank: a.bank, label: withLast4(String(a.name ?? a.bank ?? 'Account'), a.last4) })),
		...store.cardList.map((c: any) => ({ id: c.accountId, bank: c.bank, label: withLast4(`${String(c.bank ?? 'Card').toUpperCase()} card`, c.last4) }))
	].filter((a, i, all) => a.id && all.findIndex((b) => b.id === a.id) === i));
	/** "SBI savings ••5505": the last four once, also when the name has them already. */
	const withLast4 = (name: string, last4?: string) => (!last4 || name.includes(last4) ? name : `${name} ••${last4}`);
	// Its payments: only the ones that fit what the form says, the best first.
	const COMMON = new Set(['fund', 'funds', 'direct', 'growth', 'plan', 'regular', 'option', 'india', 'the', 'and', 'sip', 'mutual', 'equity', 'equities', 'monthly', 'payment', 'bill', 'limited', 'ltd', 'private', 'pvt', 'upi']);
	const words = $derived(name.toLowerCase().split(/[^a-z]+/).filter((w) => w.length >= 3 && !COMMON.has(w)));
	const like = $derived.by(() => {
		const want = parseAmount(amount) ?? 0;
		return store.transactions
			.filter((t: any) => (t.amount < 0) === out && (!acct || t.accountId === acct) && (!want || Math.abs(Math.abs(t.amount) - want) <= want * 0.4))
			.map((t: any) => {
				const text = `${t.merchant ?? ''} ${t.counterparty ?? ''} ${M.transactionDisplayName(t, store.merchantNames)}`.toLowerCase();
				const hit = words.filter((w) => text.includes(w)).length;
				const off = want ? Math.abs(Math.abs(t.amount) - want) / want : 0;
				return { t, hit, off };
			})
			// A name word, or the amount near enough: never a far one that only shares the account.
			.filter((x: any) => x.hit > 0 || x.off <= 0.02)
			.sort((a: any, b: any) => b.hit - a.hit || a.off - b.off || String(b.t.date).localeCompare(String(a.t.date)))
			.map((x: any) => x.t)
			.slice(0, 30);
	});
	let all = $state(false);
	const acctOf = (id: string) => accounts.find((a) => a.id === id);
	function pickLink(id: string) {
		link = id;
		const t = store.transactions.find((x: any) => x.id === id);
		if (t?.accountId) acct = t.accountId;
	}
	let error = $state('');
	let busy = $state(false);

	async function save(e: Event) {
		e.preventDefault();
		const n = parseAmount(amount);
		if (!name.trim()) return void (error = 'Type a name.');
		if (n === null || n <= 0) return void (error = 'Type an amount above 0, like 649.');
		if (!start) return void (error = 'Pick a day.');
		error = '';
		busy = true;
		const old = from?.p2 ?? { account_id: null, category_id: pay?.p2?.categoryId ?? null, kind: out ? 'bill' : 'income' };
		const f = { ...old, account_id: acct || null, name: name.trim(), amount_minor: Math.round(n * 100) * (out ? -1 : 1), cadence, start_on: start };
		const ok = await store.saveRecurring(f, series?.id ?? '', link);
		busy = false;
		if (ok) onclose();
		else error = 'Not saved. Try again.';
	}
</script>

<Sheet title={series ? `Change ${from.name}` : 'Recurring payment'} sub={out ? 'Money that goes out' : 'Money that comes in'} {onclose}>
	<form id="rec-form" onsubmit={save}>
		<label>Name<input bind:value={name} maxlength="80" autocomplete="off" /></label>
		<label>Usual amount<input bind:value={amount} inputmode="decimal" autocomplete="off" /></label>
		<fieldset><legend>Every</legend>
			<div class="seg">{#each EVERY as [id, word] (id)}<button type="button" aria-pressed={cadence === id} onclick={() => (cadence = id)}>{word}</button>{/each}</div>
		</fieldset>
		<div class="f">A day when it is due<DayInput label="A day when it is due" bind:value={start} /></div>
		<fieldset><legend>Paid from</legend>
			<div class="accts">
				<button type="button" class="acct" aria-pressed={!acct} onclick={() => (acct = '')}>Any account</button>
				{#each accounts as a (a.id)}<button type="button" class="acct" aria-pressed={acct === a.id} onclick={() => (acct = a.id)}><BankMark bank={a.bank} size={13} />{a.label}</button>{/each}
			</div>
		</fieldset>
		<fieldset><legend>Its payment</legend>
			{#if like.length}
				<ul class="pays">
					{#each all ? like : like.slice(0, 5) as t (t.id)}{@const a = acctOf(t.accountId)}
						<li><button type="button" class="pay" aria-pressed={link === t.id} onclick={() => (link === t.id ? (link = '') : pickLink(t.id))}>
							<span class="logo"><BankMark bank={a?.bank ?? t.bank} size={16} /></span>
							<span class="what"><b>{M.transactionDisplayName(t, store.merchantNames)}</b><small>{M.formatDate(t.date)}{#if a}{` · ${a.label}`}{/if}</small></span>
							<span class="amt num">₹{M.formatGrouped(Math.abs(t.amount))}</span>
							<span class="tick" aria-hidden="true">{#if link === t.id}✓{/if}</span>
						</button></li>
					{/each}
				</ul>
				{#if like.length > 5 && !all}<Button small kind="quiet" onclick={() => (all = true)}>Show {like.length - 5} more</Button>{/if}
			{:else}<p class="hint">No payment fits this name, amount and account yet.{#if series?.p2?.payee_id} It keeps the payee it follows.{/if}</p>{/if}
		</fieldset>
		<p class="hint">The app counts on from this day. It finds the payments in your bank by the payee of that payment, the account and the amount.</p>
		{#if error}<p class="err" role="alert">{error}</p>{/if}
	</form>
	{#snippet foot()}<Button kind="quiet" onclick={onclose}>Cancel</Button><Button kind="main" type="submit" form="rec-form" {busy} disabled={store.offline}>{series ? 'Save' : 'Add'}</Button>{/snippet}
</Sheet>

<style>
	form { display: grid; grid-template-columns: minmax(0, 1fr); gap: 14px; min-width: 0; }
	label, .f { min-width: 0; display: grid; grid-template-columns: minmax(0, 1fr); gap: 6px; color: var(--dim-1); font-size: 13px; font-weight: 600; }
	input { width: 100%; min-width: 0; box-sizing: border-box; }
	input, .f :global(.day > input) { min-height: 44px; padding: 0 12px; border: 1px solid var(--border-normal); border-radius: var(--r-md); background: var(--surface); color: var(--fg); font: inherit; font-size: 16px; font-weight: 500; }
	input:focus-visible, .f :global(.day > input:focus-visible) { outline: 2px solid var(--focus); outline-offset: 1px; }
	fieldset { margin: 0; padding: 0; border: 0; min-width: 0; }
	legend { padding: 0 0 6px; color: var(--dim-1); font-size: 13px; font-weight: 600; }
	.seg { display: grid; grid-template-columns: repeat(4, 1fr); gap: 6px; }
	.seg button { min-height: 44px; border-radius: var(--r-md); background: var(--chip); font-size: 14px; font-weight: 600; }
	.seg button[aria-pressed='true'] { background: var(--accent-container); color: var(--accent-text); }
	.accts { display: flex; flex-wrap: wrap; gap: 6px; }
	.pays { list-style: none; margin: 0 0 6px; padding: 0; display: grid; gap: 6px; }
	.pay { width: 100%; display: grid; grid-template-columns: 32px minmax(0, 1fr) auto 18px; align-items: center; gap: 10px; min-height: 56px; padding: 8px 12px; border: 1px solid transparent; border-radius: var(--r-md); background: var(--chip); color: var(--fg); font: inherit; text-align: left; }
	.pay[aria-pressed='true'] { background: var(--accent-container); border-color: var(--accent); }
	.logo { display: grid; place-items: center; width: 32px; height: 32px; border-radius: 50%; background: var(--surface); }
	.what { display: grid; min-width: 0; }
	.what b { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 15px; font-weight: 600; }
	.what small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--dim-1); font-size: 12px; }
	.amt { font-size: 14px; font-weight: 600; }
	.tick { color: var(--accent-text); font-weight: 700; }
	.acct { display: inline-flex; align-items: center; gap: 6px; min-height: 40px; padding: 0 12px; border-radius: 999px; background: var(--chip); color: var(--fg); font: inherit; font-size: 14px; font-weight: 600; }
	.acct[aria-pressed='true'] { background: var(--accent-container); color: var(--accent-text); }
	.hint { margin: 0; color: var(--dim-2); font-size: 13px; }
	.err { margin: 0; color: var(--debit); font-size: 13px; font-weight: 600; }
</style>
