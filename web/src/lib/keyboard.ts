// The phone's keyboard: the page has no event for it. A text field has the focus, and the window (or what
// is seen of it, on an iPhone) is much lower than it was at this width.
const FIELD = 'input:not([type=checkbox], [type=radio], [type=button], [type=submit], [type=range], [type=file], [type=color]), textarea, [contenteditable=true]';
/** At least this much is taken away: the bars of a browser that come and go are smaller. */
export const KEYS = 150;

/** Is it open? Told at the start and at each change. */
export function onKeyboard(tell: (open: boolean) => void): () => void {
	const tallest = new Map<number, number>();
	let was: boolean | undefined;
	const look = () => {
		if (typeof innerHeight === 'undefined') return; // the page is gone
		const seen = Math.min(innerHeight, visualViewport ? visualViewport.height * visualViewport.scale : innerHeight);
		const full = Math.max(tallest.get(innerWidth) ?? 0, innerHeight);
		tallest.set(innerWidth, full);
		const open = full - seen > KEYS && !!document.activeElement?.matches(FIELD);
		if (open !== was) tell((was = open));
	};
	look();
	// After the focus moved from one field to the next.
	const later = () => setTimeout(look, 60);
	addEventListener('resize', look);
	visualViewport?.addEventListener('resize', look);
	addEventListener('focusin', later);
	addEventListener('focusout', later);
	return () => {
		removeEventListener('resize', look);
		visualViewport?.removeEventListener('resize', look);
		removeEventListener('focusin', later);
		removeEventListener('focusout', later);
	};
}
