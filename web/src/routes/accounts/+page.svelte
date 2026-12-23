<script lang="ts">
	import { springOut } from '#lib/motion.ts';
	import { flip } from 'svelte/animate';
	// Accounts: every bank, its accounts and cards, when it was last
	// fetched and how that went, with Fetch and Cancel.
	import { store, M } from '#lib/store.svelte.ts';
	import { ago, freshnessText as stateText } from '#lib/insights.ts';
	import BankMark from '#lib/ui/BankMark.svelte';
	import NetworkMark from '#lib/ui/NetworkMark.svelte';
	import Header from '#lib/sections/Header.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import AccountLock from '#lib/ui/AccountLock.svelte';
	import Sparkline from '#lib/ui/Sparkline.svelte';
	import { press } from '#lib/motion.ts';
	import { filterToQuery } from '#lib/urlFilter.ts';

	const rupees = (n: number) => '₹' + M.formatGrouped(n);
	// What a card owes, in whole rupees, as on Bills and Home (QA R1-19).
	const whole = (n: number) => '₹' + M.formatGrouped(Math.round(n));
	// AN7: arrange mode shows up and down buttons beside each bank.
	let arranging = $state(false);
	const accountsOf = (txdb: string) => store.balances.filter((x: any) => x.bank === txdb && x.accountType !== 'credit');
	const cardsOf = (txdb: string) => store.cardList.filter((c: any) => c.bank === txdb);
	// The fetcher's status line in the product's words: the result, and the
	// count of each warning (balance mismatches, …), never file paths.
	function summary(msg: string): string {
		const parts = String(msg || '').split(/\s+·\s+/).map((p) => p.trim()).filter(Boolean);
		const out: string[] = [];
		for (const [i, p] of parts.entries()) {
			if (/\/|\.html?\b|\.png\b/.test(p)) continue;
			let x = i === 0 ? p.replace(/^[A-Za-z]+:\s*/, '') : p.split(':')[0];
			x = x.replace(/\s*\([^)]*\)/g, '').replace(/\.$/, '').trim();
			if (x) out.push(x);
		}
		return out.join(' · ');
	}
	const checksOf = (bank: string) => Object.values(store.balanceChecks).filter((c: any) => c.bank === bank);
	const checkText = (c: any) =>
		`${c.key.split('|')[1] === 'credit' ? 'Card' : 'Savings'} ••${c.key.split('|')[2]}: the payments here are ${rupees(Math.abs(c.gap))} different from the bank${c.firstDate ? ', since ' + M.formatDate(c.firstDate) : ''}. A payment may be missing or counted twice.`;
	// QA R1-23: open Transactions on the accounts of this bank whose payments
	// do not add up to the bank's figure (all of the bank's accounts if none is known).
	function checkHref(bank: string) {
		const known = new Set(store.accountOptions.map((o: any) => o.key));
		const bad = Object.values(store.balanceChecks)
			.filter((c: any) => c.bank === bank && known.has(c.key))
			.map((c: any) => c.key);
		const accounts = bad.length ? bad : store.accountOptions.filter((o: any) => o.bank === bank).map((o: any) => o.key);
		const qs = filterToQuery({ ...M.defaultFilter(), accounts });
		return qs ? `/transactions?${qs}` : '/transactions';
	}
</script>

{#snippet since(b: any, id: string)}
	{@const s = b.since?.[id]}
	{#if s}<span class="since" title={s.start ? 'This is the first payment of the account' : 'The oldest payment in Pennywise'}>from {new Date(s.on + 'T00:00').toLocaleDateString('en-IN', { day: 'numeric', month: 'short', year: 'numeric' })}{s.start ? ' · complete' : ''}</span>{/if}
{/snippet}

{#snippet arrows(b: any)}
	{@const i = store.banks.findIndex((x: any) => x.id === b.id)}
	<span class="arrows">
		<button aria-label="Move {b.label} up" disabled={i === 0} onclick={() => store.moveBank(b.id, -1)}><Icon name="up" size={16} /></button>
		<button aria-label="Move {b.label} down" disabled={i === store.banks.length - 1} onclick={() => store.moveBank(b.id, 1)}><Icon name="down" size={16} /></button>
	</span>
{/snippet}

<svelte:head><title>Accounts · pennywise</title></svelte:head>

<main class="page" class:wide={store.wide}>
	{#if !store.wide}<Header back />{/if}
	<header class="top">
		<h1>Accounts</h1>
		<div class="actions">
			<button class="btn ghost" aria-pressed={arranging} onclick={() => (arranging = !arranging)}>{arranging ? 'Done' : 'Arrange'}</button>
			<a class="btn ghost" href="/settings">Set up banks</a>
			<button class="btn" disabled={!!store.running} onclick={() => store.fetchAll()}>{store.running ? 'Fetching…' : 'Fetch all'}</button>
		</div>
	</header>

	{#if store.wide}
		<section class="card">
			<table class="tbl acc">
				<thead>
					<tr><th>Bank</th><th>Account</th><th class="r">Balance or owed</th><th>90 days</th><th>Last fetch</th><th class="grow">Result</th><th class="r"></th></tr>
				</thead>
					{#each store.banks as b (b.id)}
						{@const st = store.fetchStatus[b.id]}
						{@const f = store.freshOf(b)}
						{@const lines = [
							...accountsOf(b.txdb).map((a: any) => ({ id: a.accountId, label: 'Savings ••' + a.last4, amount: rupees(a.balance), word: '', tone: '', network: '', lockable: true })),
							...cardsOf(b.txdb).map((c: any) => {
								const p = M.billParts(c);
								const owed = Math.round(c.p2?.owed ?? 0);
								return { lockable: false, network: c.network, id: c.accountId, label: 'Card ••' + c.last4, amount: owed ? whole(Math.abs(owed)) : '', word: owed < 0 ? 'credit' : owed ? 'owed' : 'nothing owed', tone: owed < 0 ? 'credit' : p.payNow > 0 ? 'debit' : '' };
							})
						]}
					<tbody animate:flip={{ duration: 360, easing: springOut }}>
						{#each lines.length ? lines : [{ id: b.id, label: b.configured ? 'No accounts read yet' : 'Not set up', amount: '', word: '', tone: '', network: '', lockable: false }] as l, i (l.id)}
							<tr class:first={i === 0}>
								<td>{#if i === 0}<span class="bk">{#if arranging}{@render arrows(b)}{/if}<BankMark bank={b.txdb} size={14} /><b>{b.label}</b><span class="sub">{b.login === 'qr' ? 'QR' : 'OTP'}</span></span>{/if}</td>
								<td class="sub">{#if l.network}<span class="net"><NetworkMark network={l.network} size={12} /></span>{/if}{l.label}{#if l.lockable}<AccountLock accountId={l.id} />{@render since(b, l.id)}{/if}</td>
								<td class="r" class:debit={l.tone === 'debit'} class:credit={l.tone === 'credit'}>{#if l.amount}<span class="num">{l.amount}</span>{/if}{#if l.word}<span class="sub gap">{l.word}</span>{/if}</td>
								<td>{#if l.lockable}<Sparkline accountId={l.id} />{/if}</td>
								<td>{#if i === 0}<span class="st {f}"><span class="dot"></span>{store.running === b.id ? 'fetching now' : ago(store.lastFetched[b.txdb], store.now)}</span>{/if}</td>
								<td class="grow sub">{#if i === 0}{#if st?.message}{summary(st.message)}{/if}{#if f === 'mismatch'}{#each checksOf(b.txdb) as c (c.key)}<span class="note">{checkText(c)}</span>{/each}<a class="mm" href={checkHref(b.txdb)}>Check the rows in Transactions</a>{/if}{#each b.notes ?? [] as n (n)}<span class="note">{n}</span>{/each}{/if}</td>
								<td class="r act">
									{#if i === 0}
										{#if st?.message}<details class="log inline"><summary>Log <Icon name="down" size={12} /></summary><pre>{st.message}</pre></details>{/if}
										{#if !b.configured || !b.installed}
											<a class="btn small ghost" href="/settings">Set up</a>
										{:else if store.running === b.id}
											<button class="btn small" use:press onclick={() => store.cancelFetch()}>Cancel</button>
										{:else}
											<button class="btn small" use:press disabled={!!store.running} onclick={() => store.startFetch(b.id)}>Fetch</button>
										{/if}
									{/if}
								</td>
							</tr>
						{/each}
					</tbody>
					{/each}
			</table>
		</section>
	{:else}
	<div class="grid">
		{#each store.banks as b, bi (b.id)}
			{@const st = store.fetchStatus[b.id]}
			{@const f = store.freshOf(b)}
			<article class="card bank stagger-in" style="--i: {bi}" animate:flip={{ duration: 360, easing: springOut }} class:off={!b.configured}>
				<header>
					{#if arranging}{@render arrows(b)}{/if}
					<span class="logo"><BankMark bank={b.txdb} size={20} /></span>
					<span class="name"><b>{b.label}</b><span class="sub">{b.login === 'qr' ? 'QR login' : 'OTP login'}</span></span>
					{#if b.configured && b.installed}
						{#if store.running === b.id}
							<button class="btn" onclick={() => store.cancelFetch()}>Cancel</button>
						{:else}
							<button class="btn" disabled={!!store.running} onclick={() => store.startFetch(b.id)}>Fetch</button>
						{/if}
					{/if}
				</header>
				{#if !b.configured}
					<p class="muted">Not set up. <a href="/settings">Add it in Settings</a>.</p>
				{:else if b.manual}
					<p class="muted">No bank sign-in: payments come from statement imports or are added by hand.</p>
				{:else if !b.installed}
					<p class="muted">Not installed yet. <a href="/settings">Install it in Settings</a>.</p>
				{:else}
					<p class="state {f}"><span class="dot"></span>{stateText[f]} · {ago(store.lastFetched[b.txdb], store.now)}</p>
					<!-- The link follows the mismatch state, not the last fetch message (QA R2-11). -->
					{#if f === 'mismatch'}{#each checksOf(b.txdb) as c (c.key)}<p class="msg">{checkText(c)}</p>{/each}
						<a class="mm hit" href={checkHref(b.txdb)}>Check the rows in Transactions</a>{/if}
					{#if st?.message}
						<p class="msg">{summary(st.message)}</p>
						{#if f !== 'mismatch' && /mismatch/i.test(st.message)}<a class="mm hit" href={checkHref(b.txdb)}>Check the rows in Transactions</a>{/if}
						<details class="log"><summary class="hit">Fetch log <Icon name="down" size={14} /></summary><pre>{st.message}</pre></details>
					{/if}
				{/if}
				{#each b.notes ?? [] as n (n)}<p class="note">{n}</p>{/each}
				<ul>
					{#each accountsOf(b.txdb) as a (a.accountId)}
						<li><span>Savings ••{a.last4} <AccountLock accountId={a.accountId} />{@render since(b, a.accountId)}</span><span class="num">{rupees(a.balance)}</span></li>
						<li class="spark-line"><span class="sub">90 days</span><Sparkline accountId={a.accountId} width={180} /></li>
					{/each}
					{#each cardsOf(b.txdb) as c (c.last4)}
						{@const p = M.billParts(c)}
						{@const owed = Math.round(c.p2?.owed ?? 0)}
						<li>
							<span>{#if c.network}<span class="net"><NetworkMark network={c.network} size={12} /></span>{/if}Card ••{c.last4}</span>
							<span class:debit={p.payNow > 0} class:credit={owed < 0}>
								{#if owed}<span class="num">{whole(Math.abs(owed))}</span> {owed < 0 ? 'in credit' : 'owed'}{:else}nothing owed{/if}
							</span>
						</li>
					{/each}
				</ul>
			</article>
		{/each}
	</div>
	{/if}
</main>

<style>
	.since {
		display: block;
		font-size: 12px;
		color: var(--dim-2);
	}
	.note {
		display: block;
		margin: 4px 0 0;
		font-size: 13px;
		color: var(--debit);
		white-space: normal;
	}
	.net {
		display: inline-block;
		vertical-align: middle;
		margin-right: 6px;
	}
	.page {
		width: min(100%, 560px);
		margin: 0 auto;
		padding: 12px 12px 48px;
		display: grid;
		gap: 18px;
	}
	.page.wide {
		width: 100%;
		margin: 0 auto;
		max-width: var(--page-max);
		padding: 24px 28px 48px;
	}
	.top {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
	}
	h1 {
		margin: 0;
		font-size: var(--t-xl);
	}
	/* Phone: the buttons go under the title, each on one line (QA R1-17). */
	.actions {
		display: flex;
		gap: 8px;
		white-space: nowrap;
	}
	.grid {
		display: grid;
		gap: 18px;
		grid-template-columns: repeat(auto-fill, minmax(320px, 1fr));
	}
	.bank.off {
		opacity: 0.7;
	}
	.bank header {
		display: flex;
		align-items: center;
		gap: 12px;
	}
	.logo {
		width: 48px;
		height: 48px;
		border-radius: var(--r-lg);
		background: var(--raised);
		display: grid;
		place-items: center;
		flex: none;
	}
	.name {
		flex: 1;
		display: grid;
	}
	.sub {
		font-size: 13px;
		color: var(--dim-2);
	}
	.btn {
		padding: 9px 16px;
		border-radius: var(--r-lg);
		font-weight: 700;
		color: var(--accent-text);
		background: var(--accent-container);
		text-decoration: none;
		font-size: 14px;
		min-height: 40px;
		display: inline-flex;
		align-items: center;
	}
	.btn:hover:not(:disabled) {
		background: var(--chip-active-hover);
	}
	.btn:disabled {
		opacity: 0.45;
	}
	.btn.ghost {
		background: var(--chip);
		color: var(--fg);
	}
	.state {
		display: flex;
		align-items: center;
		gap: 8px;
		margin: 14px 0 4px;
		font-size: 14px;
		font-weight: 600;
	}
	.dot {
		width: 8px;
		height: 8px;
		border-radius: 50%;
		background: var(--credit);
	}
	.stale .dot,
	.never .dot {
		background: var(--dim-4);
	}
	.failed,
	.mismatch {
		color: var(--debit);
	}
	.failed .dot,
	.mismatch .dot {
		background: var(--debit);
	}
	.msg {
		margin: 0 0 8px;
		font-size: 13px;
		color: var(--dim-2);
		overflow-wrap: anywhere;
	}
	.mm {
		font-size: 13px;
		font-weight: 700;
		color: var(--accent-text);
	}
	.log {
		margin-top: 6px;
		font-size: 12px;
		color: var(--dim-2);
	}
	.log summary {
		cursor: pointer;
		font-weight: 600;
		list-style: none;
		display: inline-flex;
		align-items: center;
		gap: 4px;
	}
	.log summary::-webkit-details-marker {
		display: none;
	}
	.log[open] summary :global(svg) {
		transform: rotate(180deg);
	}
	.log pre {
		margin: 6px 0 0;
		padding: 10px;
		border-radius: var(--r-md);
		background: var(--sunken);
		white-space: pre-wrap;
		overflow-wrap: anywhere;
		font-family: var(--mono);
		max-height: 200px;
		overflow: auto;
	}
	.muted {
		color: var(--dim-2);
	}
	.muted a {
		color: var(--accent-text);
	}
	ul {
		list-style: none;
		margin: 8px 0 0;
		padding: 10px 0 0;
		border-top: 1px solid var(--sep);
		display: grid;
		gap: 8px;
	}
	li {
		display: flex;
		justify-content: space-between;
		font-size: 14px;
	}
	.acc .act {
		white-space: nowrap;
	}
	.log.inline {
		display: inline-block;
		margin: 0 8px 0 0;
		vertical-align: middle;
		position: relative;
	}
	.log.inline pre {
		position: absolute;
		right: 0;
		top: 26px;
		z-index: 5;
		width: min(560px, 60vw);
		box-shadow: var(--elev);
		text-align: left;
	}
	.acc tr.first td {
		border-top: 1px solid var(--sep);
	}
	.acc tbody tr:first-child td {
		border-top: 0;
	}
	.acc td {
		border-bottom: 0;
	}
	.bk {
		display: inline-flex;
		align-items: center;
		gap: 8px;
	}
	.sub {
		color: var(--dim-2);
		font-size: 12px;
	}
	.gap {
		margin-left: 4px;
	}
	.st {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		font-size: 12px;
	}
	.st .dot {
		width: 7px;
		height: 7px;
		border-radius: 50%;
		background: var(--credit);
	}
	.st.stale .dot,
	.st.never .dot {
		background: var(--dim-4);
	}
	.st.failed,
	.st.mismatch {
		color: var(--debit);
	}
	.st.failed .dot,
	.st.mismatch .dot {
		background: var(--debit);
	}
	.btn.small {
		padding: 5px 12px;
		min-height: 30px;
		font-size: 12px;
	}
	.arrows {
		display: inline-flex;
		gap: 2px;
		margin-right: 6px;
	}
	.arrows button {
		width: 36px;
		height: 36px;
		border-radius: var(--r-md);
		display: grid;
		place-items: center;
		background: var(--raised);
		color: var(--fg);
		border: 0;
	}
	.arrows button:disabled {
		opacity: 0.3;
	}
	.spark-line {
		border-top: 0 !important;
		padding-top: 0 !important;
	}
	.spark-line .sub {
		font-size: 12px;
		color: var(--dim-3);
	}
</style>
