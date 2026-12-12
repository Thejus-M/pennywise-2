<script lang="ts">
	import type { Snippet } from 'svelte';
	import { dragToClose } from './gestures.ts';

	let {
		title,
		onclose,
		children,
		wide = false
	}: { title: string; onclose: () => void; children: Snippet; wide?: boolean } = $props();

	let sheet = $state<HTMLElement>();

	function key(e: KeyboardEvent) {
		if (e.key === 'Escape') onclose();
	}

	// The page behind a sheet must not scroll under your finger.
	$effect(() => {
		const prev = document.body.style.overflow;
		document.body.style.overflow = 'hidden';
		return () => {
			document.body.style.overflow = prev;
		};
	});
</script>

<svelte:window onkeydown={key} />

<!-- svelte-ignore a11y_click_events_have_key_events -->
<div class="scrim" role="presentation" onclick={(e) => e.target === e.currentTarget && onclose()}>
	<div class="sheet" class:wide role="dialog" aria-modal="true" aria-label={title} bind:this={sheet}>
		<div class="grab" use:dragToClose={{ sheet: () => sheet, onclose }}>
			<span class="handle" aria-hidden="true"></span>
			<div class="head">
				<h2>{title}</h2>
				<button class="icon" onclick={onclose} aria-label="Close"
					><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg></button
				>
			</div>
		</div>
		<div class="body stack">
			{@render children()}
		</div>
	</div>
</div>

<style>
	.scrim {
		position: fixed;
		inset: 0;
		background: var(--scrim);
		display: grid;
		place-items: end center;
		z-index: 20;
		animation: fade var(--t-mid) var(--ease-out);
	}
	.sheet {
		width: min(560px, 100%);
		max-height: 92dvh;
		overflow: auto;
		overscroll-behavior: contain;
		background: var(--raised);
		border-radius: var(--radius-sheet) var(--radius-sheet) 0 0;
		box-shadow: var(--elev);
		padding: 0 var(--s-5) calc(var(--s-6) + env(safe-area-inset-bottom));
		animation: rise var(--t-mid) var(--ease-out);
	}
	.grab {
		position: sticky;
		top: 0;
		z-index: 1;
		background: var(--raised);
		padding-top: var(--s-2);
		margin-bottom: var(--s-2);
		touch-action: none;
	}
	.handle {
		display: block;
		width: 40px;
		height: 5px;
		border-radius: 999px;
		background: var(--muted);
		opacity: 0.45;
		margin: 0 auto var(--s-1);
	}
	.head {
		display: flex;
		justify-content: space-between;
		align-items: center;
		min-height: 48px;
	}
	.head h2 {
		margin: 0;
		font-size: var(--t-lg);
	}
	.head .icon {
		margin-right: calc(-1 * var(--s-2));
	}
	.sheet.wide {
		width: min(1080px, 100%);
	}
	@media (min-width: 700px) {
		.scrim {
			place-items: center;
			padding: var(--s-6);
		}
		.sheet {
			border-radius: var(--radius-sheet);
			padding-top: var(--s-2);
		}
		.handle {
			display: none;
		}
		.grab {
			touch-action: auto;
		}
	}
	@keyframes fade {
		from {
			opacity: 0;
		}
	}
	@keyframes rise {
		from {
			transform: translateY(48px);
			opacity: 0.4;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.scrim,
		.sheet {
			animation: none;
		}
	}
</style>
