<script lang="ts">
	import { message } from './api.ts';
	import { ledger, undo } from './ledger.svelte.ts';

	async function doUndo(id: string) {
		try {
			await undo(id);
		} catch (e) {
			ledger.toast = { text: message(e) };
		}
	}
</script>

{#if ledger.toast}
	<div class="toast" role="status">
		<span>{ledger.toast.text}</span>
		{#if ledger.toast.undo}
			<button class="link" onclick={() => doUndo(ledger.toast!.undo!)}>Undo</button>
		{/if}
	</div>
{/if}

<style>
	.toast {
		position: fixed;
		left: 50%;
		transform: translateX(-50%);
		bottom: calc(84px + env(safe-area-inset-bottom));
		z-index: 30;
		display: flex;
		gap: var(--s-4);
		align-items: center;
		background: var(--raised);
		color: var(--fg);
		border: 1px solid var(--line);
		box-shadow: var(--elev);
		border-radius: var(--radius);
		padding: var(--s-3) var(--s-4);
		max-width: calc(100% - 2 * var(--s-4));
	}
	@media (min-width: 700px) {
		.toast {
			bottom: var(--s-6);
		}
	}
</style>
