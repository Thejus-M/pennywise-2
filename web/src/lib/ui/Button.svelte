<script lang="ts">
	// The one button with words. `main`: one for each view. `tonal`: a second good action, or "Yes".
	// `quiet`: Cancel and small actions. `danger`: remove, erase. With `href` it is a link.
	import type { Snippet } from 'svelte';
	import Icon, { type IconName } from './Icon.svelte';
	import { press } from '#lib/motion.ts';

	let {
		kind = 'normal',
		small = false,
		icon = undefined,
		href = undefined,
		type = 'button',
		form = undefined,
		disabled = false,
		busy = false,
		label = undefined,
		title = undefined,
		pressed = undefined,
		first = false,
		onclick = undefined,
		children
	}: {
		kind?: 'main' | 'tonal' | 'normal' | 'quiet' | 'danger';
		small?: boolean;
		icon?: IconName;
		href?: string;
		type?: 'button' | 'submit';
		/** The id of the form it sends, when it stands outside of it. */
		form?: string;
		disabled?: boolean;
		/** Works now: a turning circle, and a second press does nothing. */
		busy?: boolean;
		/** For screen readers, when the words alone do not say what it is about. */
		label?: string;
		title?: string;
		/** An on/off button: true shows the amber tint. */
		pressed?: boolean;
		/** Takes the focus when it appears (the safe answer of a question). */
		first?: boolean;
		onclick?: (e: MouseEvent) => void;
		children: Snippet;
	} = $props();

	let el = $state<HTMLElement>();
	$effect(() => {
		if (first) el?.focus();
	});
</script>

{#snippet inner()}
	{#if busy}<span class="turn" aria-hidden="true"></span>{:else if icon}<Icon name={icon} size={16} />{/if}
	{@render children()}
{/snippet}

{#if href}
	<a class="b {kind}" class:small {href} aria-label={label} {title} use:press {onclick}>{@render inner()}</a>
{:else}
	<button bind:this={el} class="b {kind}" class:small class:on={pressed} aria-pressed={pressed} {type} {form} {disabled} aria-disabled={busy || undefined} aria-busy={busy || undefined} aria-label={label} {title} use:press onclick={(e) => (busy ? e.preventDefault() : onclick?.(e))}>{@render inner()}</button>
{/if}

<style>
	.b {
		flex: none;
		display: inline-flex;
		align-items: center;
		justify-content: center;
		gap: 8px;
		min-height: var(--ctl);
		padding: 0 14px;
		border-radius: var(--r-md);
		background: var(--chip);
		color: var(--fg);
		font-family: var(--sans);
		font-size: 14px;
		font-weight: 700;
		text-decoration: none;
		white-space: nowrap;
		transition: background-color var(--t-fast) var(--ease-out), color var(--t-fast) var(--ease-out);
	}
	.b.small { min-height: var(--ctl-sm); padding: 0 10px; font-size: 13px; }
	@media (pointer: coarse) {
		.b { position: relative; }
		.b::after { content: ''; position: absolute; inset: -2px 0; }
		.b.small::after { inset: -6px 0; }
		.b.main:not(.small) { min-height: 44px; }
	}
	.b.main { background: var(--accent); color: var(--on-accent); }
	.b.tonal { background: var(--accent-container); color: var(--accent-text); }
	.b.quiet { background: none; color: var(--dim-1); }
	.b.danger { background: none; color: var(--debit); }
	.b.on { background: var(--accent-container); color: var(--accent-text); }
	@media (hover: hover) {
		.b:hover { background: var(--chip-hover); }
		.b.main:hover { background: color-mix(in srgb, var(--accent) 88%, var(--fg)); }
		.b.tonal:hover { background: var(--chip-active-hover); }
		.b.quiet:hover { background: var(--fill-hover); color: var(--fg); }
		.b.danger:hover { background: var(--debit-container); }
		.b.on:hover { background: var(--chip-active-hover); }
	}
	.b:disabled { opacity: 0.45; pointer-events: none; }
	.turn {
		width: 14px;
		height: 14px;
		border-radius: 50%;
		border: 2px solid currentColor;
		border-right-color: transparent;
		animation: turn 0.7s linear infinite;
	}
	@media (prefers-reduced-motion: reduce) { .turn { animation-duration: 2.4s; } }
	@keyframes turn { to { transform: rotate(360deg); } }
</style>
