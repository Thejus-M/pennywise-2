// One place for the feel of a tap: every button, link, switch and choice in the app vibrates a little when a
// finger presses it. On `click`, not on `pointerdown`: a scroll that starts on a button must not vibrate, and
// Chrome allows no vibration before the first tap has ended. iPhone browsers have no vibration.
import { buzz, touched, type Buzz } from './motion.ts';

const TAPS =
	'button, a[href], [role="button"], [role="switch"], [role="tab"], [role="radio"], [role="option"], [role="menuitem"], summary, label, select, input[type="checkbox"], input[type="radio"]';
const CHOICE = '[role="switch"], [role="tab"], [role="radio"], [role="option"], select, input, [aria-pressed]';

/** How a tap on this element feels; null: nothing to press here. */
export function feel(target: Element | null): Buzz | null {
	const el = target?.closest?.(TAPS);
	if (!el || (el as HTMLButtonElement).disabled || el.getAttribute('aria-disabled') === 'true') return null;
	if (el.matches('.main, .danger')) return 'press';
	if (el.matches('label')) return (el as HTMLLabelElement).control?.matches('input[type="checkbox"], input[type="radio"]') ? 'pick' : null;
	return el.matches(CHOICE) ? 'pick' : 'tap';
}

export function startTouch(): () => void {
	let finger = false;
	const down = (e: PointerEvent) => (finger = e.pointerType === 'touch' || e.pointerType === 'pen');
	const click = (e: MouseEvent) => {
		if (!finger || !e.isTrusted) return;
		touched();
		const kind = feel(e.target as Element | null);
		if (kind) buzz(kind);
	};
	// An empty listener: without one, an iPhone does not show the pressed look (`:active`).
	const none = () => {};
	addEventListener('pointerdown', down, { capture: true, passive: true });
	addEventListener('click', click, { capture: true });
	addEventListener('touchstart', none, { passive: true });
	return () => {
		removeEventListener('pointerdown', down, { capture: true });
		removeEventListener('click', click, { capture: true });
		removeEventListener('touchstart', none);
	};
}
