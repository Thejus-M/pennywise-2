<script lang="ts">
	// The photo of a bill: zoom at the pointer (up to 24x), drag, pinch, turn.
	// A tall receipt opens at full width, from its top; the wheel then scrolls it.
	// While part of it is out of view, a small map shows where you are.
	import IconBtn from '#lib/ui/IconBtn.svelte';
	import { untrack, type Snippet } from 'svelte';

	let { src, alt = 'Photo of the bill', count = 1, at: photo = 0, onat, onturn, extra }: { src: string; alt?: string; /** Photos of this bill, the one shown, and a way to another. */ count?: number; at?: number; onat?: (i: number) => void; /** The user turned the photo by so many degrees more: it stays so. */ onturn?: (by: number) => void; extra?: Snippet } = $props();

	const MAX = 24;
	let box = $state<HTMLDivElement>();
	let cw = $state(0);
	let ch = $state(0);
	let nw = $state(0);
	let nh = $state(0);
	let turn = $state(0);
	let z = $state(1);
	let x = $state(0);
	let y = $state(0);
	let failed = $state(false);
	let smooth = $state(false);
	let later: ReturnType<typeof setTimeout> | undefined;

	const flat = $derived(turn % 2 === 0);
	const pw = $derived(flat ? nw : nh);
	const ph = $derived(flat ? nh : nw);
	/** Zoom 1: a tall bill fills the width, anything else shows whole. */
	const whole = $derived(pw && ph && cw && ch ? Math.min(cw / pw, ch / ph) : 0);
	const base = $derived(pw && cw ? (ph / pw > 1.2 ? Math.min(cw / pw, whole * 6) : whole) : 0);
	const min = $derived(base ? Math.min(1, whole / base) : 1);
	const W = $derived(pw * base * z);
	const H = $derived(ph * base * z);
	const hold = (v: number, size: number, room: number) => (size <= room ? (room - size) / 2 : Math.min(0, Math.max(room - size, v)));
	const px = $derived(hold(x, W, cw));
	const py = $derived(hold(y, H, ch));
	const over = $derived(W > cw + 1 || H > ch + 1);

	function zoomTo(next: number, cx = cw / 2, cy = ch / 2, ease = false) {
		const n = Math.min(MAX, Math.max(min, next));
		const k = n / z;
		smooth = ease;
		x = cx - (cx - px) * k;
		y = cy - (cy - py) * k;
		z = n;
	}
	function reset() {
		smooth = true;
		turn = 0;
		z = 1;
		x = y = 0;
	}
	function rotate() {
		smooth = false;
		turn = (turn + 1) % 4;
		z = 1;
		x = y = 0;
		// Three taps are one turn: it is saved after the last one.
		clearTimeout(later);
		later = setTimeout(() => { if (turn) onturn?.(turn * 90); }, 900);
	}
	const at = (e: { clientX: number; clientY: number }) => {
		const r = box!.getBoundingClientRect();
		return [e.clientX - r.left, e.clientY - r.top] as const;
	};
	function wheel(e: WheelEvent) {
		e.preventDefault();
		smooth = false;
		if (e.ctrlKey || e.metaKey) {
			const [cx, cy] = at(e);
			zoomTo(z * Math.exp(-e.deltaY * (Math.abs(e.deltaY) < 40 ? 0.01 : 0.0022)), cx, cy);
			return;
		}
		x = px - (e.shiftKey ? e.deltaY : e.deltaX);
		y = py - (e.shiftKey ? 0 : e.deltaY);
	}
	// The browser's own wheel listeners are passive: this one must stop the page zoom.
	$effect(() => {
		const el = box;
		if (!el) return;
		el.addEventListener('wheel', wheel, { passive: false });
		return () => el.removeEventListener('wheel', wheel);
	});

	const fingers = new Map<number, { clientX: number; clientY: number }>();
	let gap0 = 0;
	let z0 = 1;
	let dragging = $state(false);
	const gap = () => {
		const [a, b] = [...fingers.values()];
		return Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY);
	};
	function down(e: PointerEvent) {
		if (e.button > 1 || (e.target as HTMLElement).closest('button')) return;
		fingers.set(e.pointerId, e);
		box!.setPointerCapture(e.pointerId);
		smooth = false;
		dragging = true;
		if (fingers.size === 2) {
			gap0 = gap();
			z0 = z;
		}
	}
	function move(e: PointerEvent) {
		const was = fingers.get(e.pointerId);
		if (!was) return;
		if (fingers.size === 1) {
			x = px + e.clientX - was.clientX;
			y = py + e.clientY - was.clientY;
		}
		fingers.set(e.pointerId, e);
		if (fingers.size === 2 && gap0 > 0) {
			const [a, b] = [...fingers.values()];
			const [cx, cy] = at({ clientX: (a.clientX + b.clientX) / 2, clientY: (a.clientY + b.clientY) / 2 });
			zoomTo((z0 * gap()) / gap0, cx, cy);
		}
	}
	function up(e: PointerEvent) {
		fingers.delete(e.pointerId);
		dragging = fingers.size > 0;
	}
	function dbl(e: MouseEvent) {
		if ((e.target as HTMLElement).closest('button')) return;
		const [cx, cy] = at(e);
		if (z > 1.05) reset();
		else zoomTo(2.5, cx, cy, true);
	}
	function key(e: KeyboardEvent) {
		if (e.target !== box) return;
		const step = 60;
		const moves: Record<string, [number, number]> = { ArrowUp: [0, step], ArrowDown: [0, -step] };
		if (moves[e.key]) {
			smooth = true;
			x = px + moves[e.key][0];
			y = py + moves[e.key][1];
		} else if (count > 1 && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) turnTo(photo + (e.key === 'ArrowLeft' ? -1 : 1));
		else if (e.key === '+' || e.key === '=') zoomTo(z * 1.4, undefined, undefined, true);
		else if (e.key === '-') zoomTo(z / 1.4, undefined, undefined, true);
		else if (e.key === '0') reset();
		else return;
		e.preventDefault();
	}
	// Another photo starts from its top.
	$effect(() => {
		void src;
		untrack(() => {
			clearTimeout(later);
			smooth = false;
			failed = false;
			nw = nh = turn = x = y = 0;
			z = 1;
		});
	});
	const turnTo = (i: number) => {
		if (i >= 0 && i < count) onat?.(i);
	};
	const MAP = 92;
	const ms = $derived(pw && ph ? Math.min(MAP / pw, MAP / ph) : 0);
</script>

<div class="pane">
	<div class="bar" role="toolbar" aria-label="Photo tools">
		<IconBtn icon="zoomout" label="Zoom out" tip="end" disabled={!base || z <= min + 0.001} onclick={() => zoomTo(z / 1.4, undefined, undefined, true)} />
		<button type="button" class="pct num" title="Show it as it opened" onclick={reset}>{Math.round(z * 100)}%</button>
		<IconBtn icon="zoomin" label="Zoom in" disabled={!base || z >= MAX} onclick={() => zoomTo(z * 1.4, undefined, undefined, true)} />
		<IconBtn icon="rotate" label="Turn the photo" disabled={!base} onclick={rotate} />
		<span class="sp"></span>
		{@render extra?.()}
	</div>
	<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
	<div
		class="stage"
		class:dragging
		class:over
		bind:this={box}
		bind:clientWidth={cw}
		bind:clientHeight={ch}
		role="group"
		aria-label="{alt}. Drag to move, plus and minus to zoom"
		tabindex="0"
		onpointerdown={down}
		onpointermove={move}
		onpointerup={up}
		onpointercancel={up}
		ondblclick={dbl}
		onkeydown={key}
	>
		{#if failed}
			<p class="fail">The photo could not be loaded.</p>
		{:else}
			<div class="sheet" class:smooth class:ready={!!nw} style="width: {W}px; height: {H}px; transform: translate({px}px, {py}px)">
				<img
					{src}
					{alt}
					draggable="false"
					style="width: {(flat ? W : H) || 0}px; height: {(flat ? H : W) || 0}px; transform: translate(-50%, -50%) rotate({turn * 90}deg)"
					onload={(e) => {
						const i = e.currentTarget as HTMLImageElement;
						nw = i.naturalWidth;
						nh = i.naturalHeight;
					}}
					onerror={() => (failed = true)}
				/>
			</div>
			{#if over && ms && z > 1.05}
				<div class="map" aria-hidden="true" style="width: {pw * ms}px; height: {ph * ms}px">
					<img {src} alt="" style="width: {nw * ms}px; height: {nh * ms}px; transform: translate(-50%, -50%) rotate({turn * 90}deg)" />
					<i style="left: {(Math.max(0, -px) / W) * 100}%; top: {(Math.max(0, -py) / H) * 100}%; width: {Math.min(1, cw / W) * 100}%; height: {Math.min(1, ch / H) * 100}%"></i>
				</div>
			{/if}
		{/if}
		{#if count > 1}
			<div class="pager" role="group" aria-label="Photos of this bill">
				<IconBtn icon="left" label="Previous photo" tip="top" disabled={photo <= 0} onclick={() => turnTo(photo - 1)} />
				{#each Array(count) as _, i (i)}<button type="button" class="dot" aria-label="Photo {i + 1} of {count}" aria-current={i === photo ? 'true' : undefined} onclick={() => turnTo(i)}></button>{/each}
				<IconBtn icon="right" label="Next photo" tip="top" disabled={photo >= count - 1} onclick={() => turnTo(photo + 1)} />
			</div>
		{/if}
	</div>
</div>

<style>
	.pane { display: grid; grid-template-rows: auto minmax(0, 1fr); min-width: 0; min-height: 0; height: 100%; }
	.bar { display: flex; align-items: center; gap: 2px; padding: 6px 8px; }
	.pct { min-width: 52px; min-height: 36px; border-radius: var(--r-md); font-size: 13px; color: var(--dim-1); }
	@media (hover: hover) { .pct:hover { background: var(--fill-hover); } }
	.sp { flex: 1; }
	.stage { position: relative; overflow: hidden; margin: 0 8px 8px; border-radius: var(--r-md); background: var(--sunken); touch-action: none; user-select: none; }
	.stage:focus-visible { outline-offset: -2px; }
	.over { cursor: grab; }
	.dragging { cursor: grabbing; }
	.sheet { position: absolute; left: 0; top: 0; opacity: 0; transform-origin: 0 0; will-change: transform; transition: opacity var(--t-mid) var(--ease-out); }
	.sheet.ready { opacity: 1; }
	.sheet.smooth { transition: opacity var(--t-mid) var(--ease-out), transform var(--t-slow) var(--ease-out), width var(--t-slow) var(--ease-out), height var(--t-slow) var(--ease-out); }
	.sheet.smooth img { transition: width var(--t-slow) var(--ease-out), height var(--t-slow) var(--ease-out); }
	img { position: absolute; left: 50%; top: 50%; max-width: none; display: block; }
	.map { position: absolute; right: 10px; bottom: 10px; overflow: hidden; border-radius: var(--r-xs); box-shadow: 0 0 0 1px var(--border-normal), 0 4px 14px rgb(0 0 0 / 0.4); background: var(--sunken); pointer-events: none; }
	.map i { position: absolute; border: 2px solid var(--accent); border-radius: 2px; box-shadow: 0 0 0 100px rgb(0 0 0 / 0.4); }
	.pager { position: absolute; left: 50%; bottom: 10px; translate: -50% 0; max-width: calc(100% - 20px); display: flex; align-items: center; padding: 2px; border-radius: var(--r-pill); background: var(--raised); box-shadow: var(--elev), inset 0 0 0 1px var(--hairline); cursor: default; }
	.dot { width: 24px; height: 36px; display: grid; place-items: center; }
	.dot::before { content: ''; width: 8px; height: 8px; border-radius: 50%; background: var(--dim-3); transition: background-color var(--t-fast) var(--ease-out); }
	.dot[aria-current]::before { background: var(--accent); }
	.fail { position: absolute; inset: 0; margin: auto; height: fit-content; text-align: center; color: var(--dim-2); font-size: 13px; }
	@media (prefers-reduced-motion: reduce) { .sheet.smooth, .sheet.smooth img { transition: none; } }
</style>
