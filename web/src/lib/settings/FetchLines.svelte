<script lang="ts">
	// Every payment that one fetch brought: new, or in Pennywise before it. And the figures of each account.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { day, money } from '#lib/format.ts';
	import { p2 } from '#lib/p2/client.ts';
	import Button from '#lib/ui/Button.svelte';
	import Segment from '#lib/ui/Segment.svelte';
	import Skeleton from '#lib/ui/Skeleton.svelte';
	import { LINE_WORDS, countLines, groupLines, type FetchLine } from './records.ts';

	let { bank, log }: { bank: string; log: any } = $props();
	const STEP = 40;
	let lines = $state<FetchLine[] | null>(null);
	let failed = $state(false);
	let show = $state('all');
	let most = $state(STEP);

	async function load() {
		failed = false;
		try {
			lines = (await p2(`/banks/${encodeURIComponent(bank)}/log/${log.seq}/lines`)).lines ?? [];
		} catch {
			failed = true;
		}
	}
	$effect(() => void load());

	const n = $derived(countLines(lines ?? []));
	const picked = $derived((lines ?? []).filter((l) => show === 'all' || l.state === show));
	const groups = $derived(groupLines(picked.slice(0, most)));
	const accounts = $derived((log.result?.accounts ?? []) as any[]);
	const figures = (a: any) => {
		const c = a.card ?? {};
		return ([
			['Balance', c.outstanding == null ? a.balance?.amount_minor : null, a.balance?.was_minor],
			['Total owed', c.outstanding, a.balance?.was_minor == null ? null : -a.balance.was_minor], ['Last bill', c.statement], ['Not billed yet', c.unbilled ?? c.purchases], ['Limit', c.limit], ['Available', c.available]
		] as [string, number | null | undefined, (number | null)?][]).filter(([, v]) => v !== null && v !== undefined);
	};
</script>

{#if failed}
	<p class="sub">The payments of this fetch did not load. <Button small kind="quiet" onclick={load}>Try again</Button></p>
{:else if !lines}
	<Skeleton kind="rows" rows={3} />
{:else}
	{#each accounts.filter((a) => figures(a).length) as a (a.name)}
		<div class="fig">
			<span class="nm"><b>{a.name}</b><small>{a.skipped ? 'the page was empty' : a.from ? `${day(a.from)} to ${day(a.to)}` : ''}</small></span>
			<dl>
				{#each figures(a) as [label, v, was] (label)}
					<div><dt>{label}</dt><dd>{money((v as number) / 100)}</dd>{#if was !== null && was !== undefined}<small>{was === v ? 'same as before' : `before: ${money(was / 100)}`}</small>{/if}</div>
				{/each}
			</dl>
		</div>
	{/each}
	{#if !lines.length}
		<p class="sub">The bank sent no payments for this period.</p>
	{:else}
		<Segment label="Payments of this fetch" value={show} onpick={(v: string) => ([show, most] = [v, STEP])} options={[
			{ id: 'all', label: `All ${lines.length}` },
			{ id: 'new', label: `New ${n.new}` },
			{ id: 'saved', label: `Saved ${n.saved}` },
			...(n.held ? [{ id: 'held', label: `To check ${n.held}` }] : [])
		]} />
		{#each groups as g (g.account)}
			<section>
				<h4>{g.account}</h4>
				<ul>
					{#each g.lines as l, i (i)}
						<li>
							<span class="what"><b>{l.text}</b><small>{day(l.on)}{l.balance_minor === null ? '' : ` · balance ${money(l.balance_minor / 100)}`}{l.hidden ? ' · hidden as a copy' : ''}</small></span>
							<span class="amt"><b class:in={l.amount_minor > 0}>{l.amount_minor > 0 ? '+' : ''}{money(l.amount_minor / 100)}</b><span class="tag {l.state}">{LINE_WORDS[l.state]}</span></span>
						</li>
					{/each}
				</ul>
			</section>
		{:else}
			<p class="sub">{show === 'new' ? 'Nothing new. Every payment was in Pennywise before this fetch.' : 'Nothing here.'}</p>
		{/each}
		{#if picked.length > most}<span><Button small kind="quiet" onclick={() => (most += 200)}>Show more ({picked.length - most})</Button></span>{/if}
	{/if}
{/if}

<style>
	.sub { margin: 0; color: var(--dim-2); font-size: 13px; }
	.fig { display: grid; gap: 8px; padding: 10px 12px; border-radius: var(--r-md); background: var(--sunken); font-size: 14px; }
	.nm { display: flex; flex-wrap: wrap; align-items: baseline; justify-content: space-between; gap: 2px 12px; }
	dl { margin: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(116px, 1fr)); gap: 10px 14px; }
	dl div { min-width: 0; display: grid; gap: 1px; align-content: start; }
	dt, small { color: var(--dim-2); font-size: 12px; }
	dd { margin: 0; font-weight: 600; font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
	section { min-width: 0; }
	h4 { margin: 6px 0 2px; font-size: 13px; font-weight: 600; color: var(--dim-1); }
	ul { margin: 0; padding: 0; list-style: none; }
	li { display: flex; align-items: center; gap: 12px; min-height: 56px; padding: 6px 0; }
	li + li { border-top: 1px solid var(--sep); }
	.what { flex: 1; min-width: 0; display: grid; gap: 2px; }
	.what b { font-size: 14px; font-weight: 500; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; overflow-wrap: anywhere; }
	.amt { flex: none; display: grid; gap: 3px; justify-items: end; }
	.amt b { font-size: 14px; font-variant-numeric: tabular-nums; }
	.amt b.in { color: var(--credit); }
	.tag { padding: 1px 8px; border-radius: 99px; background: var(--sunken); color: var(--dim-1); font-size: 12px; }
	.tag.new { background: color-mix(in oklab, var(--credit) 16%, transparent); color: var(--credit); }
	.tag.held { background: color-mix(in oklab, var(--pending) 18%, transparent); color: var(--pending); }
</style>
