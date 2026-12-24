<script lang="ts">
	// An on/off switch with its name and one line of what it does. The whole row is the control:
	// a click, Space or Enter flips it. `bare`: the name is only for screen readers. role="switch" tells a screen reader it is on or off.
	let { checked, label, hint = '', bare = false, disabled = false, onchange }: { checked: boolean; label: string; hint?: string; bare?: boolean; disabled?: boolean; onchange: (v: boolean) => void } = $props();
</script>

<button type="button" class="sw" class:bare role="switch" aria-label={bare ? label : undefined} aria-checked={checked} {disabled} onclick={() => onchange(!checked)}>
	{#if !bare}<span class="txt">
		<span class="lbl">{label}</span>
		{#if hint}<span class="hint">{hint}</span>{/if}
	</span>{/if}
	<span class="track" aria-hidden="true"><span class="thumb"></span></span>
</button>

<style>
	.sw {
		display: flex;
		align-items: center;
		gap: 16px;
		width: 100%;
		min-height: 48px;
		padding: 8px 0;
		border: 0;
		background: none;
		color: var(--fg);
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.sw.bare {
		width: auto;
		min-width: 44px;
		min-height: 44px;
		padding: 0;
	}
	.sw:disabled {
		opacity: 0.5;
		cursor: not-allowed;
	}
	.txt {
		flex: 1;
		min-width: 0;
		display: grid;
		gap: 2px;
	}
	.lbl {
		font-size: 14px;
		font-weight: 600;
	}
	.hint {
		font-size: 13px;
		line-height: 1.45;
		color: var(--dim-2);
	}
	.track {
		position: relative;
		flex: none;
		width: 44px;
		height: 26px;
		border-radius: 13px;
		background: var(--track);
		transition: background-color var(--t-fast) var(--ease-out);
	}
	.thumb {
		position: absolute;
		top: 3px;
		left: 3px;
		width: 20px;
		height: 20px;
		border-radius: 50%;
		background: var(--dim-1);
		box-shadow: 0 1px 3px rgb(0 0 0 / 0.3);
		transition:
			translate var(--t-fast) var(--ease-out),
			background-color var(--t-fast) var(--ease-out);
	}
	.sw[aria-checked='true'] .track {
		background: var(--accent-container);
	}
	.sw[aria-checked='true'] .thumb {
		translate: 18px 0;
		background: var(--accent-text);
	}
	.sw:focus-visible {
		outline: none;
	}
	.sw:focus-visible .track {
		box-shadow: 0 0 0 2px var(--focus);
	}
	@media (prefers-reduced-motion: reduce) {
		.track,
		.thumb {
			transition: none;
		}
	}
</style>
