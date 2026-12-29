// A photo that is drawn again keeps its camera data, the right way up.
import { expect, test } from 'vitest';
import { exifOf, withCameraData } from './photo-data.ts';

const txt = (s: string) => [...s].map((c) => c.charCodeAt(0));
/** One entry: the way the picture is turned (6: a quarter). */
const tiff = (le: boolean) => (le ? [0x49, 0x49, 42, 0, 8, 0, 0, 0, 1, 0, 0x12, 1, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0] : [0x4d, 0x4d, 0, 42, 0, 0, 0, 8, 0, 1, 1, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0, 0, 0, 0, 0]);
const jpeg = (t: number[]) => [0xff, 0xd8, 0xff, 0xe1, 0, t.length + 8, ...txt('Exif\0\0'), ...t, 0xff, 0xdb, 1, 2, 3];
const drawn = new Blob([new Uint8Array([0xff, 0xd8, 0xff, 0xe0, 9, 9])]);

test.each([true, false])('it goes along from a JPEG, a HEIC, a PNG and a WebP (little end first: %s)', async (le) => {
	const t = tiff(le);
	const files = { jpeg: jpeg(t), heic: [...txt('....ftypheic....mdat'), 0, 0, 0, 6, ...txt('Exif\0\0'), ...t, 7, 7], png: [...txt('PNG....'), ...txt('eXIf'), ...t, 1, 1, 1], webp: [...txt('RIFF....WEBPEXIF'), 26, 0, 0, 0, ...t, 0, 0] };
	for (const [kind, f] of Object.entries(files)) {
		const out = new Uint8Array(await (await withCameraData(drawn, new Blob([new Uint8Array(f)]))).arrayBuffer());
		expect([...out.slice(0, 4)], kind).toEqual([0xff, 0xd8, 0xff, 0xe1]);
		const len = out[4] * 256 + out[5];
		expect([...out.slice(4 + len)], kind).toEqual([0xff, 0xe0, 9, 9]); // the drawn picture follows, whole
		const got = exifOf(out)!;
		expect(got[le ? 18 : 19], kind).toBe(1);
	}
	expect(exifOf(new Uint8Array(jpeg(t)))).toHaveLength(t.length);
});
test('no camera data, or broken data: the drawn photo goes up as it is', async () => {
	for (const f of [[], [1, 2, 3], txt('Exif but no head'), [...txt('II*\0'), ...Array(20).fill(0)]]) expect(await withCameraData(drawn, new Blob([new Uint8Array(f)]))).toBe(drawn);
	const cut = await withCameraData(drawn, new Blob([new Uint8Array([...txt('Exif\0\0II*\0'), 255, 255, 255, 255, 0, 0])]));
	expect(cut.size).toBeGreaterThan(drawn.size);
});
