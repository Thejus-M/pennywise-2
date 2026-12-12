<!-- A small bank mark next to an account, ported from the Omarchy widget's
     SbiLogo / HdfcLogo / IciciLogo / AxisLogo / IndmoneyLogo (personal,
     unofficial approximations drawn with shapes; not the banks' own logos).
     Colours are fixed, not themed, so a mark stays recognisable. Renders
     nothing for a bank it does not know. -->
<script module lang="ts">
	export type Bank = 'sbi' | 'hdfc' | 'icici' | 'axis' | 'indmoney';
	/** The bank an account belongs to, from its bank name (or its own name). */
	export function bankOf(...names: (string | null | undefined)[]): Bank | null {
		const t = names.filter(Boolean).join(' ').toLowerCase();
		if (/\bsbi\b|state bank/.test(t)) return 'sbi';
		if (/\bhdfc\b/.test(t)) return 'hdfc';
		if (/\bicici\b/.test(t)) return 'icici';
		if (/\baxis\b/.test(t)) return 'axis';
		if (/indmoney/.test(t)) return 'indmoney';
		return null;
	}
</script>

<script lang="ts">
	let { bank, size = 14 }: { bank: Bank | null; size?: number } = $props();
	const uid = $props.id();
	// SBI: a blue disc with a keyhole (a round hole and a slot down to the edge).
	const sbi = (() => {
		const c = 0.5, R = 0.5, r = 0.14, w = 0.055;
		const yo = c + Math.sqrt(R * R - w * w);
		const yh = c + Math.sqrt(r * r - w * w);
		return `M ${c + w} ${yo} A ${R} ${R} 0 1 0 ${c - w} ${yo} L ${c - w} ${yh} A ${r} ${r} 0 1 1 ${c + w} ${yh} Z`;
	})();
	// HDFC: four red corner brackets round a blue square.
	const bracket = (i: number) => {
		const a = 0.42, t = 0.154;
		const right = i === 1 || i === 2, bottom = i === 2 || i === 3;
		const pts = [[0, 0], [a, 0], [a, t], [t, t], [t, a], [0, a]];
		return pts.map(([x, y], k) => `${k ? 'L' : 'M'} ${right ? 1 - x : x} ${bottom ? 1 - y : y}`).join(' ') + ' Z';
	};
	const poly = (pts: number[][]) => pts.map(([x, y], k) => `${k ? 'L' : 'M'} ${x} ${y}`).join(' ') + ' Z';
</script>

{#if bank}
	<svg class="bm" width={size} height={size} viewBox="0 0 1 1" role="img" aria-label={bank.toUpperCase()}>
		{#if bank === 'sbi'}
			<path d={sbi} fill="#22409A" />
		{:else if bank === 'hdfc'}
			{#each [0, 1, 2, 3] as i (i)}<path d={bracket(i)} fill="#FE0000" />{/each}
			<rect x="0.35" y="0.35" width="0.3" height="0.3" fill="#003397" />
		{:else if bank === 'icici'}
			<defs>
				<linearGradient id="ig{uid}" x1="0.75" y1="0.15" x2="0.25" y2="0.85" gradientUnits="userSpaceOnUse">
					<stop offset="0" stop-color="#BE2A2A" /><stop offset="1" stop-color="#EF7F1A" />
				</linearGradient>
			</defs>
			<ellipse cx="0.5" cy="0.5" rx="0.38" ry="0.5" transform="rotate(26 0.5 0.5)" fill="url(#ig{uid})" />
			<ellipse cx="0.62" cy="0.23" rx="0.1" ry="0.092" fill="#fff" />
			<path
				d="M 0.68 0.41 C 0.68 0.5945 0.445 0.6765 0.445 0.82 C 0.4175 0.8805 0.3625 0.8805 0.335 0.82 C 0.335 0.6765 0.48 0.5945 0.48 0.41 C 0.53 0.30 0.63 0.30 0.68 0.41 Z"
				fill="#fff"
			/>
		{:else if bank === 'axis'}
			<path d={poly([[0, 1], [0.26, 1], [0.62, 0], [0.36, 0]])} fill="#97144D" />
			<path d={poly([[0.56, 0.5], [0.82, 0.5], [1, 1], [0.74, 1]])} fill="#C12A7B" />
		{:else if bank === 'indmoney'}
			<path d={poly([[0, 0.08], [0.22, 0.08], [0.22, 1], [0, 1]])} fill="#2B5CE6" />
			<path d={poly([[0.34, 1], [0.34, 0.8], [1, 0.2], [1, 0.4]])} fill="#4FA3F7" />
			<path d={poly([[0.62, 0.08], [1, 0.08], [1, 0.46]])} fill="#4FA3F7" />
		{/if}
	</svg>
{/if}

<style>
	.bm {
		flex: none;
		vertical-align: -0.15em;
	}
</style>
