// "Try it" in Settings: a made-up bill, drawn here and read here. It says if this device can do it.
import { guess, type Guess } from './guess.ts';
import { readHere } from './here.ts';

export const SHOP = 'Sample Kirana Store';
export const TOTAL = 431.5;
const LINES = [['Date: 14/12/2026', ''], ['Rice 5 kg', '280.00'], ['Milk 1 L', '66.00'], ['Bread', '45.50'], ['Soap', '40.00'], ['Grand Total', 'Rs. 431.50']] as const;

export async function sampleBill(): Promise<File> {
	const c = document.createElement('canvas');
	[c.width, c.height] = [900, 1100];
	const g = c.getContext('2d')!;
	g.fillStyle = '#fff';
	g.fillRect(0, 0, c.width, c.height);
	g.fillStyle = '#111';
	g.textAlign = 'center';
	g.font = '600 52px sans-serif';
	g.fillText(SHOP, 450, 130);
	g.font = '40px sans-serif';
	LINES.forEach(([left, right], i) => {
		const y = 270 + i * 120;
		g.textAlign = 'left';
		g.fillText(left, 80, y);
		g.textAlign = 'right';
		g.fillText(right, 820, y);
	});
	const b = await new Promise<Blob | null>((ok) => c.toBlob(ok, 'image/png'));
	if (!b) throw new Error('This browser cannot draw the sample bill.');
	return new File([b], 'sample-bill.png', { type: 'image/png', lastModified: Date.UTC(2026, 11, 20) });
}
/** `ok`: the total was read right, to the paisa. */
export async function tryHere(): Promise<{ ok: boolean; seconds: number; first: Guess }> {
	const file = await sampleBill();
	const from = performance.now();
	const first = guess(await readHere(file), '2026-12-20');
	return { ok: first.total === TOTAL, seconds: (performance.now() - from) / 1000, first };
}
