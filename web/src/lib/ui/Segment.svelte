<script lang="ts" generics="T extends string">
	// Choose one of a few. Arrow keys, Home and End move the choice; one pill glides to it.
	import Icon, { type IconName } from './Icon.svelte';
	import { glide } from '#lib/motion.ts';

	let {
		options,
		value,
		onpick,
		label,
		tabs = false,
		full = false,
		title = false
	}: {
		options: { id: T; label: string; icon?: IconName; count?: number; title?: string }[];
		value: T;
		onpick: (v: T) => void;
		label: string;
		/** The options are views of the page, not a value. */
		tabs?: boolean;
		/** As wide as its place. */
		full?: boolean;
		/** Stands where the title of a card stands: no box around it. */
		title?: boolean;
	} = $props();

	let host = $state<HTMLElement>();
	function key(e: KeyboardEvent) {
		const at = options.findIndex((o) => o.id === value);
		const to = { ArrowRight: at + 1, ArrowDown: at + 1, ArrowLeft: at - 1, ArrowUp: at - 1, Home: 0, End: options.length - 1 }[e.key];
		if (to === undefined) return;
		e.preventDefault();
		const i = (to + options.length) % options.length;
		onpick(options[i].id);
		host?.querySelectorAll<HTMLElement>('button')[i]?.focus();
	}
</script>

<div class="seg" class:full class:title role={tabs ? 'tablist' : 'radiogroup'} aria-label={label} tabindex="-1" bind:this={host} use:glide={{ active: '.on', radius: 'var(--r-sm)', ...(title ? { bg: 'var(--fill-selected)' } : {}) }} onkeydown={key}>
	{#each options as o (o.id)}
		{@const on = o.id === value}
		<button type="button" role={tabs ? 'tab' : 'radio'} aria-selected={tabs ? on : undefined} aria-checked={tabs ? undefined : on} tabindex={on ? 0 : -1} class:on title={o.title} onclick={() => onpick(o.id)}>{#if o.icon}<Icon name={o.icon} size={16} />{/if}<span>{o.label}</span>{#if o.count}<span class="n">{o.count}</span>{/if}</button>
	{/each}
</div>

<style>
	.seg {
		display: inline-flex;
		max-width: 100%;
		padding: 3px;
		border-radius: var(--r-md);
		background: var(--chip);
		isolation: isolate;
	}
	.seg.full { display: flex; }
	.seg.full button { flex: 1; }
	button {
		position: relative;
		display: inline-flex;
		align-items: center;
		justify-content: center;
		gap: 6px;
		min-height: calc(var(--ctl) - 6px);
		padding: 0 14px;
		border-radius: var(--r-sm);
		color: var(--dim-1);
		font-size: 13px;
		font-weight: 600;
		white-space: nowrap;
	}
	/* The rim of the box takes the tap too: 44px on touch. */
	button::before { content: ''; position: absolute; inset: -3px 0; min-width: 44px; }
	button.on { color: var(--accent-text); }
	@media (hover: hover) { button:not(.on):hover { color: var(--fg); } }
	.n { font-size: 12px; font-weight: 600; color: var(--dim-2); }
	.on .n { color: inherit; }
	.title { padding: 0; margin-left: -10px; background: none; }
	.title button { min-height: 28px; padding: 0 10px; color: var(--dim-2); }
	.title button.on { color: var(--fg); }
	@media (max-width: 899px) { .title { margin-left: 0; } .title button { min-height: 40px; } }
	@media (max-width: 359px) { button { padding: 0 9px; } }
</style>
