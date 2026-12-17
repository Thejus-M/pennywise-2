<script lang="ts">
	// Card network marks from the widget's BrandMark.qml.
	let { network, size = 14 }: { network: string; size?: number } = $props();
	const n = $derived(String(network || '').toUpperCase());
</script>

{#if n === 'MASTERCARD'}
	<svg viewBox="0 0 1.6 1" style="height: calc({size * 0.7} * var(--dp))" aria-label="Mastercard" role="img">
		<circle cx="0.5" cy="0.5" r="0.5" fill="#EB001B" />
		<circle cx="1.1" cy="0.5" r="0.5" fill="#F79E1B" fill-opacity="0.85" />
	</svg>
{:else if n === 'RUPAY'}
	<svg viewBox="0 0 1.2 1" style="height: calc({size * 0.7} * var(--dp))" aria-label="RuPay" role="img">
		<polygon points="0.1,0 0.55,0.5 0.1,1" fill="#F47920" />
		<polygon points="0.6,0 1.05,0.5 0.6,1" fill="#008C44" />
	</svg>
{:else if n === 'VISA'}
	<span class="visa" aria-label="Visa">VISA</span>
{:else if n === 'AMEX' || n === 'DINERS'}
	<span class="word">{n}</span>
{/if}

<style>
	svg {
		display: block;
		flex: none;
	}
	.word {
		font-weight: 700;
		font-size: var(--fs-caption);
	}
	.visa {
		font-weight: 700;
		font-style: italic;
		font-size: var(--fs-caption);
		color: #6b7bd6;
		letter-spacing: 0.02em;
	}
</style>
