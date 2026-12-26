<script lang="ts">
	// What works on your bills now: the home server and the model on this computer.
	import { p2 } from '#lib/p2/client.ts';
	import { tune } from './tune.svelte.ts';
	type Models = { home: { model: string; photos: boolean; busy: boolean } | null; here: string[] };
	let models = $state<Models | null>(null);
	$effect(() => {
		void tune.home;
		void p2<Models>('/models').then((m) => (models = m)).catch(() => (models = null));
	});
</script>

{#if models}
	<section class="card" id="now">
		<h3>Now</h3>
		<dl>
			{#if tune.value('ai_home') !== false}<div><dt><i class="dot" class:on={models.home}></i>Home server</dt><dd>{#if models.home}{models.home.model}<small>{models.home.busy ? 'Busy with a job' : 'Free'} · {models.home.photos ? 'reads photos' : 'cannot read photos now'}</small>{:else}Does not answer{/if}</dd></div>{/if}
			<div><dt><i class="dot" class:on={models.here.length}></i>This computer</dt><dd>{models.here.length ? models.here.join(', ') : 'Ollama does not answer'}</dd></div>
		</dl>
	</section>
{/if}

<style>
	dl { margin: 0; display: grid; }
	div { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 2px 16px; padding: 9px 0; font-size: 14px; }
	div + div { border-top: 1px solid var(--sep); }
	dt { display: flex; align-items: center; gap: 10px; color: var(--dim-1); }
	.dot { width: 9px; height: 9px; border-radius: 50%; background: var(--dim-4); }
	.dot.on { background: var(--credit); }
	dd { margin: 0; font-weight: 600; overflow-wrap: anywhere; }
	small { display: block; color: var(--dim-2); font-weight: 500; }
</style>
