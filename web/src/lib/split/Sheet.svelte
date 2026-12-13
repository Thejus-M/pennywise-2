<script lang="ts">
	// One pop-up for the splitter: a centred dialog on wide screens, a bottom sheet on the phone.
	// Esc, the scrim and the × close it; focus moves in and comes back to where it was.
	import type { Snippet } from 'svelte';
	import { onMount } from 'svelte';

	let { title, sub = '', onclose, children, foot }: { title: string; sub?: string; onclose: () => void; children: Snippet; foot?: Snippet } = $props();
	let box: HTMLDivElement;
	onMount(() => {
		const before = document.activeElement as HTMLElement | null;
		(box.querySelector('input,button:not(.sh-x),select,textarea') as HTMLElement | null)?.focus();
		document.body.style.overflow = 'hidden';
		return () => {
			document.body.style.overflow = '';
			before?.focus?.();
		};
	});
	// Swipe the sheet down by its top bar to close it (phone).
	let dy = $state(0);
	let y0: number | null = null;
	const down = (e: PointerEvent) => { if (e.pointerType !== 'mouse') { y0 = e.clientY; (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId); } };
	const move = (e: PointerEvent) => { if (y0 !== null) dy = Math.max(0, e.clientY - y0); };
	const up = () => { if (y0 === null) return; y0 = null; if (dy > 80) onclose(); dy = 0; };
	function key(e: KeyboardEvent) {
		if (e.key === 'Escape') { e.stopPropagation(); onclose(); }
		if (e.key !== 'Tab') return;
		const f = [...box.querySelectorAll<HTMLElement>('button,input,select,textarea,[tabindex="0"]')].filter((x) => !x.hasAttribute('disabled'));
		if (!f.length) return;
		if (e.shiftKey && document.activeElement === f[0]) { e.preventDefault(); f[f.length - 1].focus(); }
		else if (!e.shiftKey && document.activeElement === f[f.length - 1]) { e.preventDefault(); f[0].focus(); }
	}
</script>

<div class="scrim" role="presentation" onclick={onclose}></div>
<div class="sheet" bind:this={box} role="dialog" aria-modal="true" aria-label={title} tabindex="-1" onkeydown={key} style={dy ? `translate: 0 ${dy}px; transition: none` : ''}>
	<div class="drag" role="presentation" onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={up}>
	<div class="grab" aria-hidden="true"></div>
	<header>
		<div class="t"><h2>{title}</h2>{#if sub}<p>{sub}</p>{/if}</div>
		<button class="sh-x" aria-label="Close" onclick={onclose}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" /></svg></button>
	</header>
	</div>
	<div class="body">{@render children()}</div>
	{#if foot}<footer>{@render foot()}</footer>{/if}
</div>

<style>
	.scrim { position: fixed; inset: 0; z-index: 60; background: var(--scrim); animation: fade 180ms var(--ease-out); }
	.sheet { position: fixed; z-index: 61; display: flex; flex-direction: column; background: var(--raised); color: var(--fg);
		left: 0; right: 0; bottom: 0; max-height: 86vh; border-radius: 28px 28px 0 0; padding-bottom: env(safe-area-inset-bottom);
		box-shadow: 0 -12px 40px rgb(0 0 0 / 0.45); animation: rise 240ms var(--ease-out); }
	@media (min-width: 900px) {
		.sheet { left: 50%; right: auto; bottom: auto; top: 50%; width: min(460px, calc(100vw - 48px)); max-height: min(720px, 86vh); border-radius: var(--r-xl); transform: translate(-50%, -50%);
			box-shadow: 0 12px 40px rgb(0 0 0 / 0.45), 0 2px 8px rgb(0 0 0 / 0.3); animation: pop 200ms var(--ease-out); }
		.grab { display: none; }
	}
	.drag { touch-action: none; }
	.sheet { transition: translate 200ms var(--ease-out); }
	.grab { width: 36px; height: 4px; border-radius: 2px; background: var(--border-normal); margin: 8px auto 0; }
	header { display: flex; align-items: flex-start; gap: 12px; padding: 16px 20px 8px; }
	.t { flex: 1; min-width: 0; }
	h2 { margin: 0; font-size: 18px; font-weight: 700; line-height: 1.3; }
	p { margin: 2px 0 0; color: var(--dim-2); font-size: 12px; }
	.sh-x { display: grid; place-items: center; width: 40px; height: 40px; touch-action: manipulation; margin: -4px -8px 0 0; border: 0; border-radius: var(--r-md); background: none; color: var(--dim-2); cursor: pointer; }
	.sh-x:hover { background: var(--fill-hover); color: var(--fg); }
	.sh-x svg { width: 18px; height: 18px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; }
	.body { flex: 1; min-height: 0; overflow: auto; overscroll-behavior: contain; padding: 4px 20px 12px; scrollbar-width: thin; }
	footer { display: flex; gap: 8px; padding: 12px 20px 16px; border-top: 1px solid var(--sep); }
	@keyframes fade { from { opacity: 0; } }
	@keyframes rise { from { transform: translateY(24px); opacity: 0; } }
	@keyframes pop { from { transform: translate(-50%, -48%) scale(0.98); opacity: 0; } }
	@media (prefers-reduced-motion: reduce) { .scrim, .sheet { animation: none; } }
</style>
