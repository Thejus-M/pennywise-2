<script lang="ts">
	// The mark of a payment with a note, a bill, or both: the same drawings as the widget's TxnMark.qml.
	// With both, the note lies on the bill and each keeps its colour.
	let { kind, size = 17 }: { kind: 'bill' | 'note' | 'both'; size?: number } = $props();
</script>

<svg viewBox="0 0 24 24" width={size} height={size} aria-hidden="true" data-mark={kind}>
	{#if kind === 'bill'}<path class="b" d="M6 2.5h12v18.2l-2-1.4-2 1.4-2-1.4-2 1.4-2-1.4-2 1.4zM9 7.5h6M9 11h6M9 14.5h3.5" />
	{:else if kind === 'note'}<path class="n" d="M4.5 3.5h15v10.5l-5.5 5.5h-9.5zM19.5 14h-5.5v5.5M8 8h8M8 11.5h5" />
	{:else}<path class="b" d="M12 9V2H2v14.6l1.7 1.2 1.7-1.2 1.7 1.2 1.7-1.2M5 6h4M5 9.5h2.5" /><path class="n" d="M9 9h13v8.5L17.5 22H9zM22 17.5h-4.5V22M12 13.5h7M12 17h3" />{/if}
</svg>

<style>
	svg { flex: none; display: block; fill: none; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; }
	.b { stroke: var(--mark-bill); }
	.n { stroke: var(--mark-note); }
</style>
