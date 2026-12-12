<!-- A card network's mark, ported from the Omarchy widget's BrandMark: the
     VISA word, Mastercard's two circles, RuPay's double triangle. Renders
     nothing for any other network. The VISA word is lighter in dark mode, so
     it can be read on a dark row (the widget's navy disappears there). -->
<script lang="ts">
	let { network, size = 12 }: { network: string | null | undefined; size?: number } = $props();
	const n = $derived((network ?? '').toLowerCase());
</script>

{#if n === 'visa'}
	<b class="visa" style:font-size="{size}px" aria-label="VISA">VISA</b>
{:else if n === 'mastercard'}
	<svg width={(size * 18) / 11} height={size} viewBox="0 0 18 11" role="img" aria-label="Mastercard">
		<circle cx="5.5" cy="5.5" r="5.5" fill="#EB001B" />
		<circle cx="12.5" cy="5.5" r="5.5" fill="#F79E1B" fill-opacity="0.85" />
	</svg>
{:else if n === 'rupay'}
	<svg width={(size * 9) / 13} height={size} viewBox="0 0 1 1" preserveAspectRatio="none" role="img" aria-label="RuPay">
		<path d="M 0.395 0 L 0 1 L 0.744 0.492 Z" fill="#F47920" />
		<path d="M 0.651 0 L 0.256 1 L 1 0.492 Z" fill="#008C44" />
	</svg>
{:else if n === 'amex'}
	<b class="amex" style:font-size="{size * 0.8}px" aria-label="American Express">AMEX</b>
{/if}

<style>
	svg {
		flex: none;
		vertical-align: -0.1em;
	}
	.visa {
		font-style: italic;
		font-weight: 900;
		letter-spacing: 0.02em;
		color: #a9b1ff;
		line-height: 1;
	}
	:global(:root[data-theme='light']) .visa {
		color: #1a1f71;
	}
	.amex {
		color: #fff;
		background: #2e77bb;
		padding: 0 3px;
		border-radius: 2px;
		line-height: 1.2;
	}
</style>
