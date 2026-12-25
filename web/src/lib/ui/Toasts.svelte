<script lang="ts">
	import Icon from '#lib/ui/Icon.svelte';
	import { store } from '#lib/store.svelte.ts';
	import { rise } from '#lib/motion.ts';
</script>

<div class="toasts" aria-live="polite">
	{#each store.toasts as t, k (t.id)}
		{@const i = store.toasts.length - 1 - k}
		<div class="toast" style="--i: {Math.min(i, 3)}" class:back={i > 0} out:rise={{ duration: 160, y: 10, scale: 0.96 }} class:debit={t.tone === 'debit'} class:credit={t.tone === 'credit'}>
			<span>{t.text}</span>
			{#if t.undo}
				<button type="button" class="act" onclick={() => { store.dismiss(t.id); t.undo?.(); }}>Undo</button>
			{/if}
			{#if t.retry}
				<button type="button" class="act" onclick={() => { store.dismiss(t.id); t.retry?.(); }}>Retry</button>
			{/if}
			<button type="button" class="x" aria-label="Close" onclick={() => store.dismiss(t.id)}><Icon name="close" size={14} /></button>
		</div>
	{/each}
</div>

<style>
	.toasts {
		position: fixed;
		left: 50%;
		/* A page with its own bar at the bottom (the bill viewer on a phone) lifts the toasts over it. */
		bottom: calc(16px + var(--toast-lift, 0px) + var(--toast-base, 0px) + env(safe-area-inset-bottom));
		transform: translateX(-50%);
		display: grid;
		z-index: var(--z-toast);
		pointer-events: none;
		width: min(calc(100vw - 32px), var(--col));
	}
	/* A stack: older toasts sit behind the newest, smaller; hover or focus fans them out. */
	.toast {
		grid-area: 1 / 1;
		pointer-events: auto;
		transform-origin: bottom center;
		transform: translateY(calc(var(--i) * -9px)) scale(calc(1 - var(--i) * 0.05));
		z-index: calc(10 - var(--i));
		transition: transform var(--t-slow) var(--ease-spring), opacity var(--t-fast) linear;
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
	/* Over the tab bar of the phone, never on it. */
	@media (max-width: 899px) { .toasts { --toast-base: calc(60px + var(--dock-h, 0px)); } }
	.toast.back { opacity: calc(1 - var(--i) * 0.22); }
	.toasts:focus-within .toast {
		transform: translateY(calc(var(--i) * -50px));
		opacity: 1;
	}
	@media (hover: hover) { .toasts:hover .toast {
		transform: translateY(calc(var(--i) * -50px));
		opacity: 1;
	} }
	@media (prefers-reduced-motion: reduce) { .toast { transition: none; } }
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
		min-height: 36px;
		padding: 0 8px;
		color: var(--accent-text);
		font-weight: 700;
	}
	.x {
		display: inline-grid;
		place-items: center;
		color: var(--dim-2);
		min-width: 36px;
		min-height: 36px;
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
