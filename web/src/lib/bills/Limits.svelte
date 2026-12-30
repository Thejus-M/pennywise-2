<script lang="ts">
	// The credit limits as in the widget: one bar for the total with a piece for each card in the colour of its bank, then a bar for
	// each limit. Two cards of one bank can share a limit: they are one bar with two pieces.
	import { store, M } from '#lib/store.svelte.ts';
	import { byBank, cardHues } from './hues.ts';
	import { canShare } from './pools.ts';
	import Button from '#lib/ui/Button.svelte';
	import InlineEdit from '#lib/ui/InlineEdit.svelte';
	import AccountMark from '#lib/ui/AccountMark.svelte';

	let { brief = false }: { /** Only the total and its cards (Home). */ brief?: boolean } = $props();
	const r = (n: number) => '₹' + M.formatGrouped(n).replace(/\.00$/, '');
	const pct = (n: number) => (n > 0 && n < 1 ? '<1%' : Math.round(n) + '%');
	const tone = (p: number) => (p >= 50 ? 'var(--debit)' : p >= 30 ? 'var(--pending)' : 'var(--credit)');
	const total = $derived(store.creditTotal);
	const cards = $derived(byBank((total.cards ?? []) as any[]));
	/** The same colour for a card on every bar. */
	const hue = $derived(cardHues(cards));
	const network = (m: any) => store.cardList.find((c: any) => c.accountId === m.accountId)?.network ?? '';
	const card = (id: string) => store.cardList.find((c: any) => c.accountId === id);
	/** A limit that the bank does not print: the user can type it. */
	const own = (p: any) => (p.members.length === 1 && card(p.members[0].accountId)?.limitOwn ? p.members[0].accountId : '');
	const save = (id: string) => (v: string | number | null) => store.write(['card-limit', id, String(v ?? '')]).then((ok: any) => (ok !== false && store.toast(v ? 'The limit is saved.' : 'The limit is gone.', 'credit'), ok));
	const about = (p: any) => p.members.some((m: any) => ((c: any) => c?.limitAbout && c.credit_limit_total)(card(m.accountId)));
	const unread = $derived(store.cardList.filter((c: any) => !hue.has(c.accountId)));
	/** Only the user knows it: ICICI prints one card's rest also when the limit is shared. */
	const offers = $derived(canShare(store.cardList, total.pools ?? []));
	const share = (one: boolean, cards: any[]) => store.write(['card-share', one ? '1' : '0', ...cards.map((c) => c.accountId)]).then((ok: any) => { if (ok !== false) store.toast(one ? 'The cards share one limit.' : 'Each card has its own limit.', 'credit'); });
	/** A card's use is best kept under 30% of its limit (for the credit score), and the total too. */
	const GOOD = 0.3;
	const mark = (used: number, limit: number) => ({ at: limit * GOOD, left: limit * GOOD - Math.max(0, used) });
	const width = (f: number) => `max(3px, ${Math.min(100, f * 100)}%)`;
</script>

{#snippet thirty(used: number, limit: number)}
	{@const m = mark(used, limit)}
	{#if limit > 0}<small class="thirty" class:over={m.left < 0}>{#if m.left < 0}<span class="num">{r(-m.left)}</span> above the 30% mark ({r(m.at)}){:else}<span class="num">{r(m.left)}</span> left before the 30% mark ({r(m.at)}){/if}</small>{/if}
{/snippet}

{#snippet key(c: any, percent: number | null)}
	<span class="key"><i style="background: {hue.get(c.accountId) ?? 'var(--track)'}"></i><AccountMark card bank={c.bank} last4={c.last4} network={network(c)} size={12} />{#if percent !== null}<b>{pct(percent)}</b>{/if}</span>
{/snippet}

<div class="limits">
	{#if total.limit > 0}
		<div class="one total">
			<div class="line"><b>{brief ? 'Credit used' : 'All cards'}</b><span class="fig"><span class="num">{r(total.used)}</span> of <span class="num">{r(total.limit)}</span></span><b class="p" style="color: {tone(total.percent)}">{pct(total.percent)}</b></div>
			<div class="meter"><div class="bar" aria-hidden="true">{#each cards as c (c.accountId)}{#if c.amount > 0}<i style="width: {width(c.fraction)}; background: {hue.get(c.accountId)}"></i>{/if}{/each}</div><span class="tick" aria-hidden="true"></span></div>
			{@render thirty(total.used, total.limit)}
			{#if !brief}<small>{#if total.available < 0}<span class="num">{r(-total.available)}</span> over the limits{:else}<span class="num">{r(total.available)}</span> free{/if}</small>
			{:else}<div class="keys">{#each cards as c (c.accountId)}{@render key(c, c.percent)}{/each}</div>{/if}
		</div>
	{/if}
	{#if !brief}
		{#each total.pools ?? [] as p (p.key)}
			<div class="one">
				<div class="line">
					<span class="keys">{#each p.members as m (m.accountId)}{@render key(m, null)}{/each}</span>
					<b class="p" style="color: {tone(p.percent)}">{pct(p.percent)}</b>
				</div>
				<div class="meter"><div class="bar" aria-hidden="true">{#each p.segments as s (s.accountId)}<i style="width: {width(s.fraction)}; background: {hue.get(s.accountId)}"></i>{/each}</div><span class="tick" aria-hidden="true"></span></div>
				<small>{#if p.credit > 0}<span class="num">{r(p.credit)}</span> in credit, limit <span class="num">{r(p.limit)}</span>{:else}<span class="num">{r(p.used)}</span> of {about(p) ? 'about ' : ''}{#if own(p)}<span class="num"><InlineEdit kind="number" value={p.limit} text={r(p.limit)} label="Credit limit" allowEmpty onsave={save(own(p))} /></span>{:else}<span class="num">{r(p.limit)}</span>{/if}{#if p.over > 0}{' · '}over the limit{/if}{/if}{#if p.cards > 1}{' · '}one limit for {p.cards} cards{/if}</small>
				{#if p.credit <= 0}{@render thirty(p.used, p.limit)}{/if}
				{#if p.how}<div class="act">{#if p.how === 'guess'}<small>The bank shows the limit on one card only.</small>{/if}<Button kind="quiet" onclick={() => share(false, p.members)}>Not shared</Button></div>{/if}
			</div>
		{/each}
		{#each offers as g (g[0].bank)}
			<div class="one act"><small>Do the {g[0].bank} cards share one limit?</small><Button onclick={() => share(true, g)}>Yes, one limit</Button></div>
		{/each}
		{#each unread as c (c.accountId)}
			<div class="one"><div class="line"><span class="keys">{@render key(c, null)}</span></div>{#if c.limitOwn}<InlineEdit kind="number" size="control" value={null} label="Credit limit of {c.bank} ••{c.last4}" empty="Add the credit limit" hint="This bank does not print it. You type it once." onsave={save(c.accountId)} />{:else}<small>The bank did not show its limit yet.</small>{/if}</div>
		{/each}
	{/if}
</div>

<style>
	.limits { display: grid; }
	.one { display: grid; gap: 6px; padding: 9px 0; }
	.one + .one { border-top: 1px solid var(--sep); }
	.line { display: flex; align-items: center; gap: 10px; min-width: 0; font-size: 14px; }
	.line .keys, .fig { flex: 1; min-width: 0; }
	.fig { color: var(--dim-1); }
	.p { margin-left: auto; }
	.total .bar { height: 10px; }
	/* The 30% mark: a thin line across the bar. */
	.meter { position: relative; }
	.tick { position: absolute; left: 30%; top: -3px; bottom: -3px; width: 2px; border-radius: 1px; background: var(--fg); opacity: 0.55; }
	.thirty { color: var(--dim-2); }
	.thirty.over { color: var(--pending); font-weight: 650; }
	.bar { display: flex; gap: 2px; height: 6px; border-radius: 999px; background: var(--track); overflow: hidden; }
	.bar i { flex: none; border-radius: 2px; }
	.bar i:last-child { border-radius: 2px 999px 999px 2px; }
	.keys { display: flex; flex-wrap: wrap; gap: 4px 14px; }
	.key { display: inline-flex; align-items: center; gap: 6px; font-size: 13px; }
	.key > i { flex: none; width: 8px; height: 8px; border-radius: 50%; }
	.act { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 6px 12px; }
	small { font-size: 12.5px; color: var(--dim-2); }
</style>
