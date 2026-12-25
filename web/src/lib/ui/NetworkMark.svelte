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
	<!-- The widget's bold slanted word, drawn: every device shows the same letters. -->
	<svg class="visa" viewBox="10 -2 321 104" style="height: calc({size * 0.55} * var(--dp))" aria-label="Visa" role="img"><path d="M52 100H28L12 0H34L42 64Q43 75 43 83Q47 76 49 71Q51 67 85 0H107ZM100 100 119 0H140L120 100ZM180 101Q161 101 151 95Q141 88 139 74L160 71Q161 78 166 82Q171 86 181 86Q206 86 206 72Q206 66 202 63Q197 59 185 56Q172 53 165 49Q159 45 156 40Q152 34 152 26Q152 14 164 6Q175 -1 193 -1Q210 -1 220 5Q230 11 233 23L212 27Q211 21 206 17Q200 13 192 13Q183 13 178 17Q173 20 173 26Q173 29 175 31Q177 34 180 35Q184 37 194 40Q206 43 211 46Q216 49 220 52Q223 55 225 60Q226 64 226 70Q226 85 215 93Q203 101 180 101ZM308 100 304 74H266L252 100H231L287 0H312L329 100ZM296 15Q295 20 289 30L274 59H302L298 27Q296 17 296 15Z" /></svg>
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
	.visa { fill: var(--visa); }
</style>
