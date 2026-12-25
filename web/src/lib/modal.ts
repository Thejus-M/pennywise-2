// What every sheet and dialog does: the focus goes in, stays in and comes back, Esc closes it, the page
// behind does not scroll, and on a phone the Back button closes the sheet and not the page.

export type ModalOptions = {
	onclose: () => void;
	/** Back closes it. Off for a sheet that writes the address of the page (the filters). */
	back?: boolean;
	on?: boolean;
};

const open: { pushed: boolean; close: () => void }[] = [];
let quiet = 0; // Back steps that this file made itself
let waiting: (() => void)[] = [];

const ours = () => !!(history.state as { modal?: boolean } | null)?.modal;

function pop(e: PopStateEvent) {
	if (quiet > 0) {
		quiet--;
		e.stopImmediatePropagation();
		if (!quiet) {
			for (const go of waiting) go();
			waiting = [];
		}
		return;
	}
	const top = open.at(-1);
	if (!top?.pushed) return;
	top.pushed = false;
	e.stopImmediatePropagation(); // the page is the same one: nobody else needs to know
	top.close();
	// It asked first ("not saved") and is still open: the next Back is for it again, not for the page.
	setTimeout(() => {
		if (open.at(-1) !== top || top.pushed) return;
		history.pushState({ ...history.state, modal: true }, '');
		top.pushed = true;
	});
}
if (typeof window !== 'undefined') window.addEventListener('popstate', pop, true);

/** After a sheet closed: its history step is gone, and a `goto` is safe. */
export const settled = () => (quiet ? new Promise<void>((r) => waiting.push(r)) : Promise.resolve());

const FOCUS = 'button, input, select, textarea, a[href], [tabindex="0"]';
const can = (x: HTMLElement) => !x.hasAttribute('disabled') && x.tabIndex >= 0;

export function modal(node: HTMLElement, options: ModalOptions) {
	let o = options;
	let stop: (() => void) | null = null;
	function start() {
		const before = document.activeElement as HTMLElement | null;
		const me = { pushed: false, close: () => o.onclose() };
		if (o.back !== false && !matchMedia('(min-width: 900px)').matches) {
			history.pushState({ ...history.state, modal: true }, '');
			me.pushed = true;
		}
		open.push(me);
		document.body.style.overflow = 'hidden';
		const all = () => [...node.querySelectorAll<HTMLElement>(FOCUS)].filter(can);
		// After the frame is in its place: a sheet that moves to the end of the page loses a focus it has already.
		queueMicrotask(() => {
			if (stop && !node.contains(document.activeElement)) (all().find((x) => !x.hasAttribute('data-close') && !x.hasAttribute('data-late')) ?? node).focus();
		});
		function key(e: KeyboardEvent) {
			if (e.key === 'Escape' && !e.defaultPrevented) {
				e.preventDefault();
				e.stopPropagation();
				o.onclose();
			}
			if (e.key !== 'Tab') return;
			const f = all();
			const at = document.activeElement;
			if (!f.length) return;
			if (e.shiftKey && (at === f[0] || at === node)) f[f.length - 1].focus();
			else if (!e.shiftKey && at === f[f.length - 1]) f[0].focus();
			else return;
			e.preventDefault();
		}
		node.addEventListener('keydown', key);
		stop = () => {
			stop = null;
			node.removeEventListener('keydown', key);
			open.splice(open.indexOf(me), 1);
			if (!open.length) document.body.style.overflow = '';
			// Closed by a button: take its step out of the history. Not when the page has gone on.
			if (me.pushed && ours()) {
				quiet++;
				history.back();
			}
			if (before?.isConnected) before.focus({ preventScroll: true });
		};
	}
	if (o.on !== false) start();
	return {
		update(next: ModalOptions) {
			o = next;
			if (o.on !== false && !stop) start();
			else if (o.on === false) stop?.();
		},
		destroy: () => stop?.()
	};
}
