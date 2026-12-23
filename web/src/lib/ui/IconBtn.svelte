<script lang="ts">
	// An icon button with its name as a tooltip (hover, or keyboard focus) and for screen readers.
	import Icon, { type IconName } from './Icon.svelte';
	import { press } from '#lib/motion.ts';

	let {
		icon,
		label,
		onclick,
		on = undefined,
		disabled = false,
		tone = '',
		tip = 'bottom',
		size = 18,
		tabindex = undefined
	}: {
		icon: IconName;
		label: string;
		onclick: (e: MouseEvent) => void;
		/** Set for a button that stays pressed. */
		on?: boolean;
		disabled?: boolean;
		tone?: '' | 'danger' | 'primary';
		tip?: 'bottom' | 'top' | 'left' | 'end';
		size?: number;
		tabindex?: number;
	} = $props();
</script>

<button type="button" class="ib {tone}" aria-label={label} aria-pressed={on} {disabled} {tabindex} data-tip={tip} use:press {onclick}>
	<Icon name={icon} {size} />
	<span class="tip" aria-hidden="true">{label}</span>
</button>

<style>
	.ib {
		position: relative;
		flex: none;
		width: 36px;
		height: 36px;
		display: grid;
		place-items: center;
		border-radius: var(--r-md);
		color: var(--dim-1);
		transition: background-color var(--t-fast) var(--ease-out), color var(--t-fast) var(--ease-out);
	}
	@media (pointer: coarse) {
		.ib { width: 44px; height: 44px; }
	}
	@media (hover: hover) {
		.ib:hover:not(:disabled) { background: var(--fill-hover); color: var(--fg); }
	}
	.ib[aria-pressed='true'] { background: var(--accent-container); color: var(--accent-text); }
	.ib.primary { background: var(--accent-container); color: var(--accent-text); }
	.ib.danger { color: var(--debit); }
	.ib:disabled { opacity: 0.35; }
	.tip {
		position: absolute;
		z-index: 6;
		top: calc(100% + 6px);
		left: 50%;
		transform: translate(-50%, -3px);
		padding: 5px 9px;
		border-radius: var(--r-sm);
		background: var(--fg);
		color: var(--bg);
		font-family: var(--sans);
		font-size: 12px;
		font-weight: 600;
		line-height: 1.3;
		white-space: nowrap;
		opacity: 0;
		visibility: hidden;
		pointer-events: none;
		transition: opacity var(--t-fast) var(--ease-out), transform var(--t-fast) var(--ease-out), visibility 0s var(--t-fast);
	}
	[data-tip='top'] .tip { top: auto; bottom: calc(100% + 6px); }
	[data-tip='left'] .tip { left: auto; right: 0; transform: translate(0, -3px); }
	[data-tip='end'] .tip { left: 0; transform: translate(0, -3px); }
	.ib:focus-visible .tip { opacity: 1; visibility: visible; transform: translate(-50%, 0); transition-delay: 0s; }
	[data-tip='left']:focus-visible .tip, [data-tip='end']:focus-visible .tip { transform: none; }
	@media (hover: hover) {
		.ib:hover .tip { opacity: 1; visibility: visible; transform: translate(-50%, 0); transition-delay: 350ms; }
		[data-tip='left']:hover .tip, [data-tip='end']:hover .tip { transform: none; }
	}
</style>
