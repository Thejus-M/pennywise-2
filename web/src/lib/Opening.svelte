<!-- R11: while a vault opens (the password check is a deliberate, slow
     Argon2 run), the logo draws itself and the balloon floats, so it is
     clear that work is happening. The page vibrates when it is done. -->
<script lang="ts">
	let { text = 'Opening your vault…' }: { text?: string } = $props();
</script>

<div class="opening" role="status" aria-live="polite">
	<svg width="120" height="120" viewBox="0 0 512 512" aria-hidden="true">
		<g transform="translate(34 53) scale(0.78)" fill="none" stroke-linecap="round">
			<path class="stem" d="M150 150V440" stroke="#f2b705" stroke-width="56" pathLength="1" />
			<path class="bowl" d="M150 270a110 110 0 1 0 220 0a110 110 0 1 0 -220 0" stroke="#f2b705" stroke-width="56" pathLength="1" />
			<g class="balloon">
				<path d="M404 140q-16 22 -4 44" stroke="#e5484d" stroke-width="12" />
				<circle cx="404" cy="96" r="44" fill="#e5484d" />
			</g>
		</g>
	</svg>
	<p>{text}</p>
	<p class="why">Your password unlocks the encryption key. This takes a few seconds on purpose.</p>
</div>

<style>
	.opening {
		position: fixed;
		inset: 0;
		z-index: 100;
		display: grid;
		place-content: center;
		justify-items: center;
		gap: var(--s-3);
		background: var(--bg);
		text-align: center;
		padding: var(--s-5);
	}
	p {
		margin: 0;
		font-weight: 700;
		font-size: var(--t-lg);
	}
	.why {
		font-weight: 400;
		font-size: var(--t-sm);
		color: var(--muted);
		max-width: 30ch;
	}
	.stem,
	.bowl {
		stroke-dasharray: 1;
		stroke-dashoffset: 1;
		animation: draw 1.6s cubic-bezier(0.65, 0, 0.35, 1) infinite;
	}
	.bowl {
		animation-delay: 0.25s;
	}
	.balloon {
		transform-origin: 404px 184px;
		animation: float 1.6s ease-in-out infinite;
	}
	@keyframes draw {
		0% {
			stroke-dashoffset: 1;
		}
		55%,
		80% {
			stroke-dashoffset: 0;
		}
		100% {
			stroke-dashoffset: -1;
		}
	}
	@keyframes float {
		0%,
		100% {
			transform: translateY(0) rotate(-4deg);
		}
		50% {
			transform: translateY(-28px) rotate(4deg);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.stem,
		.bowl,
		.balloon {
			animation: none;
			stroke-dashoffset: 0;
		}
	}
</style>
