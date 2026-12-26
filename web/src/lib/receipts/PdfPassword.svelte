<script lang="ts">
	// A bill's PDF that has a password. It opens the file on this device only: it is not saved or sent.
	import { store } from '#lib/store.svelte.ts';
	import Sheet from '#lib/ui/Sheet.svelte';
	import Button from '#lib/ui/Button.svelte';

	let typed = $state('');
	const ask = $derived(store.pdfAsk);
	function open(e: SubmitEvent) {
		e.preventDefault();
		const p = typed;
		typed = '';
		if (p) ask?.done(p);
	}
</script>

{#if ask}
	<Sheet title="This PDF has a password" sub={ask.name} size={420} onclose={() => ask.done(null)}>
		<form id="pdf-password" onsubmit={open}>
			<label for="pdf-pw">Password</label>
			<!-- svelte-ignore a11y_autofocus -->
			<input id="pdf-pw" type="password" autocomplete="off" autofocus bind:value={typed} aria-invalid={ask.wrong} aria-describedby="pdf-pw-say" />
			<p id="pdf-pw-say" class:bad={ask.wrong} role="status">{ask.wrong ? 'That password is not right. Try again.' : 'It is only used here to open the file.'}</p>
		</form>
		{#snippet foot()}<Button onclick={() => ask.done(null)}>Cancel</Button><Button kind="main" type="submit" form="pdf-password" disabled={!typed}>Open</Button>{/snippet}
	</Sheet>
{/if}

<style>
	form { display: grid; gap: 6px; }
	label { font-size: 13px; color: var(--dim-1); }
	input { height: 48px; padding: 0 14px; border: 0; border-radius: var(--r-lg); background: var(--surface); color: var(--fg); font: inherit; font-size: 16px; }
	input:focus { outline: none; box-shadow: 0 0 0 2px var(--focus); }
	p { margin: 0; font-size: 13px; color: var(--dim-2); }
	p.bad { color: var(--debit); }
</style>
