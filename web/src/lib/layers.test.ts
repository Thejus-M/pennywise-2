import { expect, it } from 'vitest';
import { readFileSync } from 'node:fs';

// A pop-up that opens from the full-screen bill must stand over it: "+ Add" once opened its list behind the bill.
it('pop-ups stand over the full-screen bill, and messages over both', () => {
	const css = readFileSync('src/lib/tokens.css', 'utf8');
	const z = (name: string) => Number(new RegExp(`--z-${name}: (\\d+)`).exec(css)![1]);
	const viewer = Number(/\.viewer \{[^}]*z-index: (\d+)/.exec(readFileSync('src/lib/receipts/BillViewer.svelte', 'utf8'))![1]);
	expect(z('sheet')).toBeGreaterThan(viewer);
	expect(z('toast')).toBeGreaterThan(z('sheet') + 1);
});
