// Touch gestures as Svelte actions. Mouse input is ignored: on a desktop the
// buttons do the same job, and a drag there usually means "select text".

type SwipeOpts = { left?: () => void; right?: () => void };

/** Horizontal swipe. Give the node `touch-action: pan-y` so the page still scrolls. */
export function swipe(node: HTMLElement, opts: SwipeOpts) {
	let o = opts;
	let id: number | null = null;
	let x0 = 0;
	let y0 = 0;
	const down = (e: PointerEvent) => {
		if (e.pointerType === 'mouse' || !e.isPrimary) return;
		id = e.pointerId;
		x0 = e.clientX;
		y0 = e.clientY;
	};
	const up = (e: PointerEvent) => {
		if (e.pointerId !== id) return;
		id = null;
		const dx = e.clientX - x0;
		const dy = e.clientY - y0;
		if (Math.abs(dx) < 60 || Math.abs(dx) < 2 * Math.abs(dy)) return;
		// A swipe is not a tap: swallow the click the browser may send after it.
		const eat = (c: Event) => {
			c.preventDefault();
			c.stopPropagation();
		};
		node.addEventListener('click', eat, { capture: true, once: true });
		setTimeout(() => node.removeEventListener('click', eat, { capture: true }), 400);
		if (dx < 0) o.left?.();
		else o.right?.();
	};
	const cancel = () => (id = null);
	node.addEventListener('pointerdown', down);
	node.addEventListener('pointerup', up);
	node.addEventListener('pointercancel', cancel);
	return {
		update: (n: SwipeOpts) => (o = n),
		destroy() {
			node.removeEventListener('pointerdown', down);
			node.removeEventListener('pointerup', up);
			node.removeEventListener('pointercancel', cancel);
		}
	};
}

type DragOpts = { sheet: () => HTMLElement | undefined; onclose: () => void };

/** Drag down on the node (a sheet's handle and title) to close the sheet. */
export function dragToClose(node: HTMLElement, opts: DragOpts) {
	let o = opts;
	let id: number | null = null;
	let y0 = 0;
	let t0 = 0;
	let dy = 0;
	const down = (e: PointerEvent) => {
		if (e.pointerType === 'mouse' || !e.isPrimary) return;
		if ((e.target as HTMLElement).closest('button, a, input, select, textarea')) return;
		id = e.pointerId;
		y0 = e.clientY;
		t0 = e.timeStamp;
		dy = 0;
		node.setPointerCapture(id);
	};
	const move = (e: PointerEvent) => {
		if (e.pointerId !== id) return;
		dy = Math.max(0, e.clientY - y0);
		const s = o.sheet();
		if (s) {
			s.style.transition = 'none';
			s.style.transform = `translateY(${dy}px)`;
		}
	};
	const up = (e: PointerEvent) => {
		if (e.pointerId !== id) return;
		id = null;
		const fast = dy / Math.max(1, e.timeStamp - t0) > 0.6;
		const s = o.sheet();
		if (dy > 100 || (fast && dy > 30)) {
			o.onclose();
		} else if (s) {
			s.style.transition = 'transform var(--t-mid) var(--ease-out)';
			s.style.transform = '';
		}
	};
	node.addEventListener('pointerdown', down);
	node.addEventListener('pointermove', move);
	node.addEventListener('pointerup', up);
	node.addEventListener('pointercancel', up);
	return {
		update: (n: DragOpts) => (o = n),
		destroy() {
			node.removeEventListener('pointerdown', down);
			node.removeEventListener('pointermove', move);
			node.removeEventListener('pointerup', up);
			node.removeEventListener('pointercancel', up);
		}
	};
}

/** Press and hold (500 ms, finger still) on touch or mouse; the click that
 *  follows the hold is swallowed. */
export function longPress(node: HTMLElement, onlong: () => void) {
	let f = onlong;
	let timer: ReturnType<typeof setTimeout> | null = null;
	let x0 = 0;
	let y0 = 0;
	const stop = () => {
		if (timer) clearTimeout(timer);
		timer = null;
	};
	const down = (e: PointerEvent) => {
		if (!e.isPrimary || e.button > 0) return;
		x0 = e.clientX;
		y0 = e.clientY;
		stop();
		timer = setTimeout(() => {
			timer = null;
			const eat = (c: Event) => {
				c.preventDefault();
				c.stopPropagation();
			};
			node.addEventListener('click', eat, { capture: true, once: true });
			setTimeout(() => node.removeEventListener('click', eat, { capture: true }), 600);
			f();
		}, 500);
	};
	const move = (e: PointerEvent) => {
		if (timer && Math.hypot(e.clientX - x0, e.clientY - y0) > 10) stop();
	};
	const menu = (e: Event) => e.preventDefault();
	node.addEventListener('pointerdown', down);
	node.addEventListener('pointermove', move);
	node.addEventListener('pointerup', stop);
	node.addEventListener('pointercancel', stop);
	node.addEventListener('contextmenu', menu);
	return {
		update: (n: () => void) => (f = n),
		destroy() {
			stop();
			node.removeEventListener('pointerdown', down);
			node.removeEventListener('pointermove', move);
			node.removeEventListener('pointerup', stop);
			node.removeEventListener('pointercancel', stop);
			node.removeEventListener('contextmenu', menu);
		}
	};
}
