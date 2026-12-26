// A small pop-up beside its button, in the top layer of the browser: no row, card or scroll box can lie
// over it or cut it off. (A row of the payments list is a layer of its own, and the next row lies over it.)
// It opens under its button, and above it where there is no room; it moves with the page.
type Set = { up?: boolean; /** The side that stays on the button's side. */ side?: 'left' | 'right' };

export function float(node: HTMLElement, set: Set = {}) {
	const host = node.parentElement!;
	node.popover = 'manual';
	node.showPopover?.();
	function place() {
		const a = host.getBoundingClientRect(), w = node.offsetWidth, h = node.offsetHeight;
		const left = set.side === 'left' ? a.left : a.right - w;
		const under = a.bottom + 6, over = a.top - 6 - h;
		const up = set.up ? over >= 8 : under + h > innerHeight - 8 && over >= 8;
		node.style.left = `${Math.max(8, Math.min(left, innerWidth - 8 - w))}px`;
		node.style.top = `${Math.max(8, Math.min(up ? over : under, innerHeight - 8 - h))}px`;
		node.style.transformOrigin = `${up ? 'bottom' : 'top'} ${set.side ?? 'right'}`;
	}
	place();
	addEventListener('scroll', place, { capture: true, passive: true });
	addEventListener('resize', place);
	const size = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(place);
	size?.observe(node);
	return {
		destroy() {
			removeEventListener('scroll', place, { capture: true });
			removeEventListener('resize', place);
			size?.disconnect();
		}
	};
}
