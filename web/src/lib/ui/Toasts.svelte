<script lang="ts">
	import Icon from '#lib/ui/Icon.svelte';
	import { store } from '#lib/store.svelte.ts';
	import { flip } from 'svelte/animate';
	import { rise, quintOut } from '#lib/motion.ts';
</script>

<div class="toasts" aria-live="polite">
	{#each store.toasts as t (t.id)}
		<div class="toast" animate:flip={{ duration: 300, easing: quintOut }} out:rise={{ duration: 160, y: 10, scale: 0.96 }} class:debit={t.tone === 'debit'} class:credit={t.tone === 'credit'}>
			<span>{t.text}</span>
			{#if t.retry}
				<button class="act" onclick={() => { store.dismiss(t.id); t.retry?.(); }}>Retry</button>
			{/if}
			<button class="x" aria-label="Close" onclick={() => store.dismiss(t.id)}><Icon name="close" size={14} /></button>
		</div>
	{/each}
</div>

<style>
	.toasts {
		position: fixed;
		left: 50%;
		bottom: calc(16px + env(safe-area-inset-bottom));
		transform: translateX(-50%);
		display: grid;
		gap: 6px;
		z-index: 50;
		width: min(calc(100vw - 32px), var(--col));
	}
	.toast {
		display: flex;
		align-items: center;
		gap: calc(8 * var(--dp));
		padding: calc(7 * var(--dp)) calc(10 * var(--dp));
		background: var(--bg);
		border: 1px solid var(--border-normal);
		border-radius: var(--radius);
		font-size: var(--fs-caption);
		box-shadow: 0 6px 24px rgb(0 0 0 / 0.35);
		animation: in var(--t-slow) var(--ease-settle);
	}
	.toast span {
		flex: 1;
	}
	.toast.debit {
		border-color: var(--debit);
	}
	.toast.credit {
		border-color: color-mix(in srgb, var(--credit) 60%, transparent);
	}
	.act {
		color: var(--accent);
		font-weight: 700;
	}
	.x {
		display: inline-grid;
		place-items: center;
		color: var(--dim-2);
		padding: 0 4px;
	}
	/* Follow through on a slight arc: in from below-left, a small overshoot. */
	@keyframes in {
		0% {
			opacity: 0;
			transform: translate(-14px, 14px) scale(0.96);
		}
		60% {
			opacity: 1;
			transform: translate(-3px, -2px) scale(1.01);
		}
	}
</style>
