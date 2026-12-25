<script lang="ts">
	// How long the local model took, for each answer: the usual time of each job, then every answer.
	import Button from '#lib/ui/Button.svelte';
	import Skeleton from '#lib/ui/Skeleton.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import { p2 } from '#lib/p2/client.ts';
	import { grouped } from '#lib/format.ts';
	import { store } from '#lib/store.svelte.ts';
	import { byDay, jobName, took, type Times } from './ai.ts';

	let data = $state<Times | null>(null);
	let failed = $state(false);
	let open = $state<number | null>(null);
	async function load() {
		failed = false;
		try {
			data = (await p2('/views/model_times')) as Times;
		} catch {
			failed = true;
		}
	}
	$effect(() => void load());
	const days = $derived(byDay(data?.rows ?? []));
	/** Payments whose category came from the AI and from nobody else. */
	const own = $derived(store.transactions.filter((t: any) => t.catSource === 'guess').map((t: any) => t.id as string));
	const asking = $derived(!!store.aiRun || Object.keys(store.aiAsking).length > 0);
	const models = $derived(new Set(data?.jobs.map((j) => j.model)));
</script>

{#if own.length && store.snap?.ai?.ready}
	<section class="card" id="again">
		<h3>Ask again</h3>
		<p class="help">The AI chose the category of {own.length} {own.length === 1 ? 'payment' : 'payments'}. It can look at them again, for example with a better model. A category that you chose never changes.</p>
		<Button disabled={store.offline} busy={asking} onclick={() => void store.askAi(own)}>Ask again about {Math.min(own.length, 500)}</Button>
	</section>
{/if}
{#if failed && !data}
	<EmptyState error title="The times did not load"><Button onclick={load}>Try again</Button></EmptyState>
{:else if !data}
	<Skeleton rows={4} />
{:else if !data.rows.length}
	<EmptyState title="No times yet" text="The model reads your bills and suggests categories. Each answer it gives from now on is listed here with its time." />
{:else}
	<section class="card" id="usual">
		<h3>Usual time</h3>
		<table>
			<thead><tr><th>Job</th><th class="n">Answers</th><th class="n">Usual</th><th class="n">Longest</th></tr></thead>
			<tbody>
				{#each data.jobs as j (j.job + j.model)}
					<tr>
						<td>{jobName(j.job)}{#if models.size > 1}<small>{j.model}</small>{/if}{#if j.failed}<small>{j.failed} without a usable answer</small>{/if}</td>
						<td class="n">{j.n}</td><td class="n">{took(j.usual_s)}</td><td class="n">{took(j.longest_s)}</td>
					</tr>
				{/each}
			</tbody>
		</table>
	</section>
	<section class="card" id="times">
		<h3>Each answer</h3>
		{#each days as d (d.day)}
			<h4>{d.day}</h4>
			<ul>
				{#each d.rows as { r, i, time } (i)}
					<li>
						<button type="button" aria-expanded={open === i} onclick={() => (open = open === i ? null : i)}>
							<span class="t num">{time}</span>
							<span class="w">{jobName(r.job)}{#if r.merchant}<small>{r.merchant}</small>{/if}{#if !r.ok}<small class="bad">No usable answer</small>{/if}</span>
							<b class="num">{took(r.seconds)}</b>
						</button>
						{#if open === i}
							<dl>
								{#if r.load_s != null && r.load_s >= 0.5}<div><dt>Loading the model</dt><dd>{took(r.load_s)}</dd></div>{/if}
								{#if r.prompt_s != null}<div><dt>Reading the question</dt><dd>{took(r.prompt_s)}{r.prompt_tokens ? `, ${grouped(r.prompt_tokens, 0)} tokens` : ''}</dd></div>{/if}
								{#if r.answer_s != null}<div><dt>Writing the answer</dt><dd>{took(r.answer_s)}{r.answer_tokens ? `, ${grouped(r.answer_tokens, 0)} tokens` : ''}</dd></div>{/if}
								<div><dt>Model</dt><dd>{r.model}</dd></div>
								{#if r.bill_id}<a href="/receipts?bill={r.bill_id}">Open the bill</a>{/if}
							</dl>
						{/if}
					</li>
				{/each}
			</ul>
		{/each}
		{#if data.total > data.rows.length}<p class="help">The newest {data.rows.length} of {grouped(data.total, 0)} answers. The usual times count all of them.</p>{/if}
	</section>
{/if}

<style>
	section + section, #usual { margin-top: 16px; }
	h3 { margin: 0 0 8px; }
	h4 { margin: 16px 0 4px; font-size: var(--t-sm); color: var(--muted); font-weight: 600; }
	table { width: 100%; border-collapse: collapse; }
	th { font-size: var(--t-sm); color: var(--muted); font-weight: 500; text-align: left; }
	th, td { padding: 8px 0; vertical-align: top; }
	tbody tr { border-top: 1px solid var(--sep); }
	.n { text-align: right; padding-left: 12px; font-variant-numeric: tabular-nums; white-space: nowrap; }
	small { display: block; color: var(--muted); font-size: var(--t-sm); overflow-wrap: anywhere; }
	small.bad { color: var(--debit); }
	ul { list-style: none; margin: 0; padding: 0; }
	li { border-top: 1px solid var(--sep); }
	li button { display: flex; align-items: baseline; gap: 12px; width: 100%; min-height: 44px; padding: 10px 0; border: 0; background: none; color: inherit; font: inherit; text-align: left; cursor: pointer; }
	.t { color: var(--muted); font-size: var(--t-sm); min-width: 5.5ch; }
	.w { flex: 1; min-width: 0; }
	b { white-space: nowrap; }
	dl { margin: 0 0 12px; padding-left: calc(5.5ch + 6px); display: grid; gap: 6px; font-size: var(--t-sm); }
	dl div { display: flex; justify-content: space-between; gap: 12px; }
	dt { color: var(--muted); }
	dd { margin: 0; text-align: right; }
	dl a { justify-self: start; min-height: 32px; display: inline-flex; align-items: center; }
	@media (max-width: 379px) { td.n { white-space: normal; } .n { padding-left: 8px; } }
</style>
