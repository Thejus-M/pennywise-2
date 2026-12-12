<script lang="ts">
	// Bank marks, redrawn from the widget's HdfcLogo/AxisLogo/SbiLogo/IciciLogo.qml
	// in a 1×1 box. Unknown banks get their initial in a ring.
	let { bank, size = 16 }: { bank: string; size?: number } = $props();
	const id = $derived(String(bank || '').toUpperCase());

	// SBI: a disc with a keyhole slot, one closed outline (no fill rule needed).
	const sbi = (() => {
		const c = 0.5, R = 0.5, r = 0.14, w = 0.055;
		const yO = c + Math.sqrt(R * R - w * w);
		const yH = c + Math.sqrt(r * r - w * w);
		return `M ${c + w} ${yO} A ${R} ${R} 0 1 0 ${c - w} ${yO} L ${c - w} ${yH} A ${r} ${r} 0 1 1 ${c + w} ${yH} Z`;
	})();
</script>

<svg
	viewBox="0 0 1 1"
	style="width: calc({size} * var(--dp)); height: calc({size} * var(--dp))"
	aria-hidden="true"
>
	{#if id === 'HDFC'}
		<rect x="0" y="0" width="1" height="1" fill="#FE0000" />
		<rect x="0.17" y="0.17" width="0.66" height="0.66" fill="#D6E6F7" />
		<rect x="0.32" y="0.32" width="0.36" height="0.36" fill="#003397" />
		<rect x="0.47" y="0" width="0.06" height="1" fill="#D6E6F7" />
		<rect x="0.42" y="0.42" width="0.16" height="0.16" fill="#001F79" />
	{:else if id === 'AXIS'}
		<polygon points="0,1 0.26,1 0.62,0 0.36,0" fill="#97144D" />
		<polygon points="0.56,0.5 0.82,0.5 1,1 0.74,1" fill="#C12A7B" />
	{:else if id === 'SBI'}
		<path d={sbi} fill="#22409A" />
	{:else if id === 'ICICI'}
		<ellipse cx="0.5" cy="0.5" rx="0.42" ry="0.5" transform="rotate(28 0.5 0.5)" fill="#BE2A2A" />
		<ellipse cx="0.52" cy="0.5" rx="0.3" ry="0.38" transform="rotate(28 0.5 0.5)" fill="#EF7F1A" />
		<circle cx="0.56" cy="0.3" r="0.07" fill="#FFFFFF" />
		<path d="M0.5 0.43 L0.6 0.43 L0.5 0.78 L0.4 0.78 Z" fill="#FFFFFF" />
	{:else}
		<circle cx="0.5" cy="0.5" r="0.45" fill="none" stroke="currentColor" stroke-width="0.08" />
		<text x="0.5" y="0.66" font-size="0.48" text-anchor="middle" fill="currentColor" font-weight="700">{id.charAt(0)}</text>
	{/if}
</svg>

<style>
	svg {
		flex: none;
		display: block;
	}
</style>
