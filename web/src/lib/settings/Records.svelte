<script lang="ts">
	// What the last 10 fetches of each bank did: the steps, the counts, and pictures of the bank's pages.
	// For the day something looks wrong. It is not in the list of Settings: a search or "About" leads here.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { untrack } from 'svelte';
	import { page } from '$app/state';
	import { p2 } from '#lib/p2/client.ts';
	import { day, moment } from '#lib/format.ts';
	import { store } from '#lib/store.svelte.ts';
	import BankMark from '#lib/ui/BankMark.svelte';
	import Button from '#lib/ui/Button.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Segment from '#lib/ui/Segment.svelte';
	import Sheet from '#lib/ui/Sheet.svelte';
	import Skeleton from '#lib/ui/Skeleton.svelte';
	import FetchLines from './FetchLines.svelte';
	import { logText, tookText } from './records.ts';

	let banks = $state<any[] | null>(null);
	let bank = $state('');
	let logs = $state<any[] | null>(null);
	let failed = $state(false);
	let open = $state(0);
	let big = $state<{ log: any; at: number } | null>(null);
	const src = (l: any, p: any) => `/api/v1/banks/${encodeURIComponent(bank)}/log/${l.seq}/photos/${p.n}`;
	/** The picture of the page where a failed fetch stopped: the last one. */
	const stopped = (l: any) => (l.photos?.length ?? 0) - 1;
	/** The counts of each account, when the payments themselves are not known (FetchLines says both). */
	const plain = (l: any): any[] => (l.result?.run_id ? [] : (l.result?.accounts ?? []));
	const OUT: Record<string, string> = { done: 'Done', failed: 'Failed', cancelled: 'Stopped' };

	async function pick(id: string) {
		[bank, logs, failed, open] = [id, null, false, 0];
		try {
			const got = (await p2(`/banks/${encodeURIComponent(id)}/log`)).logs ?? [];
			if (bank !== id) return;
			logs = got;
			open = got[0]?.seq ?? 0;
		} catch {
			if (bank === id) failed = true;
		}
	}
	async function load() {
		failed = false;
		const asked = page.url.searchParams.get('bank');
		// The app knows the banks already: the records come at the same time as the list, not after it.
		const early = store.banks.find((b: any) => b.id === asked)?.id ?? store.banks[0]?.id;
		const got = early ? pick(early) : null;
		try {
			banks = (await p2('/views/banks')).banks ?? [];
			const want = (banks?.find((b) => b.id === asked) ?? banks?.[0])?.id;
			if (want && want !== early) await pick(want);
			else await got;
			if (!want) [bank, failed] = ['', false]; // the early guess asked for a bank that is not there
		} catch {
			failed = true;
		}
	}
	// At the start (a reload too: no navigation is told then), and when "See the page" of another bank is tapped here.
	const wanted = $derived(page.url.searchParams.get('bank'));
	$effect(() => {
		void wanted;
		untrack(() => void load());
	});
	async function copy(l: any) {
		try {
			await navigator.clipboard.writeText(logText(l));
			store.toast('Record copied, without the pictures.', 'credit');
		} catch {
			store.toast('The browser did not allow the copy.', 'debit');
		}
	}
	const turn = (n: number) => { if (big) big = { ...big, at: (big.at + n + big.log.photos.length) % big.log.photos.length }; };
	const keys = (e: KeyboardEvent) => { if (big && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) { e.preventDefault(); turn(e.key === 'ArrowLeft' ? -1 : 1); } };
</script>

<svelte:window onkeydown={keys} />

<section class="card">
	<p class="help">The last 10 fetches of each bank, encrypted in your vault. The oldest one goes when a new one comes. A failed fetch also keeps the pages of the login, up to the one where it stopped. What was typed, codes and QR codes are covered.</p>
	{#if failed}
		<EmptyState error title="The records did not load"><Button onclick={() => (bank ? pick(bank) : load())}>Try again</Button></EmptyState>
	{:else if !banks}
		<Skeleton kind="rows" rows={3} />
	{:else if !banks.length}
		<EmptyState title="No bank yet" text="The records of its fetches show here." />
	{:else}
		{#if banks.length > 1}<Segment label="Bank" value={bank} onpick={pick} options={banks.map((b) => ({ id: b.id, label: store.bankLabel(b.id) === 'Bank' ? b.label || b.bank.toUpperCase() : store.bankLabel(b.id) }))} />{/if}
		{#if !logs}<Skeleton kind="rows" rows={3} />
		{:else if !logs.length}<EmptyState title="No fetch is kept yet" text="Fetch this bank. Its record shows here." />
		{:else}
			<ul class="recs">
				{#each logs as l (l.seq)}
					<li>
						<button type="button" class="rec" aria-expanded={open === l.seq} onclick={() => (open = open === l.seq ? 0 : l.seq)}>
							<span class="dot {l.outcome}" aria-hidden="true"></span>
							<span class="nm"><b>{moment(l.started_at)}</b><span class="sub">{OUT[l.outcome] ?? l.outcome} · {l.full ? 'all history' : 'new only'} · {tookText(l)}{l.result ? ` · ${l.result.added} new, ${l.result.matched ?? 0} already saved` : ''}</span></span>
							{#if l.photos?.length}<span class="sub ph"><Icon name="image" size={14} />{l.photos.length}</span>{/if}
							<Icon name={open === l.seq ? 'up' : 'down'} size={16} />
						</button>
						{#if open === l.seq}
							<div class="in">
								{#if l.error}<p class="bad">{l.error}</p>{/if}
								{#if l.outcome === 'failed'}
									{#if stopped(l) >= 0}<button type="button" class="stopped" aria-label="The bank's page where it stopped: show it big" onclick={() => (big = { log: l, at: stopped(l) })}><img src={src(l, l.photos[stopped(l)])} alt="The bank's page where the fetch stopped" /></button>
									{:else if !l.photos?.length}<p class="sub">No picture of the bank's page was kept for this one.</p>{/if}
								{/if}
								{#each l.warnings ?? [] as w, i (i)}<p class="warn">{w}</p>{/each}
								{#each plain(l) as a (a.name)}
									<p class="sub"><b>{a.name}</b>: {a.read} read, {a.new} new, {a.already_saved} saved before, {a.held} to look at{a.from ? ` · ${day(a.from)} to ${day(a.to)}` : ''}{a.skipped ? ' · the page was empty' : ''}</p>
								{/each}
								{#if (l.photos?.length ?? 0) > (l.outcome === 'failed' ? 1 : 0)}
									<div class="shots">
										{#each l.photos as p, i (p.n)}<button type="button" onclick={() => (big = { log: l, at: i })}><img src={src(l, p)} alt="" loading="lazy" /><span>{p.step}</span></button>{/each}
									</div>
								{/if}
								{#if l.result?.run_id}<FetchLines {bank} log={l} />{/if}
								<details><summary>Steps</summary><pre>{(l.steps ?? []).join('\n')}</pre></details>
								<span><Button kind="quiet" small icon="copy" onclick={() => copy(l)}>Copy the record</Button></span>
							</div>
						{/if}
					</li>
				{/each}
			</ul>
		{/if}
	{/if}
</section>

{#if big}
	{@const p = big.log.photos[big.at]}
	<Sheet title={p.step} sub="{moment(p.at)} · {big.at + 1} of {big.log.photos.length}" size={720} onclose={() => (big = null)}>
		<img class="big" src={src(big.log, p)} alt="The bank's page: {p.step}" />
		{#snippet foot()}<Button kind="quiet" icon="left" disabled={(big?.log.photos.length ?? 0) < 2} onclick={() => turn(-1)}>Before</Button><Button kind="quiet" icon="right" disabled={(big?.log.photos.length ?? 0) < 2} onclick={() => turn(1)}>Next</Button>{/snippet}
	</Sheet>
{/if}

<style>
	ul { margin: 0; padding: 0; list-style: none; }
	.recs li + li { border-top: 1px solid var(--sep); }
	.rec { display: flex; align-items: center; gap: 12px; width: 100%; min-height: 60px; padding: 8px 4px; text-align: left; border-radius: var(--r-md); }
	@media (hover: hover) { .rec:hover { background: var(--fill-hover); } }
	.nm { flex: 1; min-width: 0; display: grid; gap: 2px; font-size: 15px; }
	.sub { color: var(--dim-2); font-size: 13px; }
	.ph { display: flex; align-items: center; gap: 4px; }
	.dot { flex: none; width: 10px; height: 10px; border-radius: 50%; background: var(--dim-4); }
	.dot.done { background: var(--credit); }
	.dot.failed { background: var(--debit); }
	.in { display: grid; grid-template-columns: minmax(0, 1fr); gap: 8px; padding: 0 4px 14px 26px; }
	.in p { margin: 0; font-size: 13px; }
	.bad { color: var(--debit); }
	.warn { color: var(--pending); }
	.shots { display: flex; gap: 10px; overflow-x: auto; padding: 4px 0 8px; scrollbar-width: thin; scroll-snap-type: x proximity; }
	.shots button { flex: 0 0 168px; display: grid; gap: 6px; text-align: left; font-size: 12px; color: var(--dim-1); scroll-snap-align: start; }
	.shots img { width: 168px; height: 110px; object-fit: cover; object-position: top; border: 1px solid var(--sep); border-radius: var(--r-md); background: #fff; }
	.stopped { display: block; width: 100%; max-width: 560px; }
	.stopped img { display: block; width: 100%; border: 1px solid var(--sep); border-radius: var(--r-md); background: #fff; }
	pre { margin: 0; max-height: 260px; overflow: auto; padding: 10px 12px; border-radius: var(--r-md); background: var(--sunken); color: var(--dim-1); font-size: 12px; line-height: 1.55; white-space: pre-wrap; overflow-wrap: anywhere; }
	summary { min-height: 44px; display: flex; align-items: center; color: var(--dim-1); font-size: 13px; cursor: pointer; }
	.big { display: block; width: 100%; border-radius: var(--r-md); border: 1px solid var(--sep); background: #fff; }
	@media (max-width: 639px) { .in { padding-left: 4px; } }
</style>
