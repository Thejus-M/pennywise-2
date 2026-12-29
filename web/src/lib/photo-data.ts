// The camera data of a photo (Exif: time, place, camera) goes along when the photo is drawn again
// smaller: a canvas drops it. It is copied as it is; what it says is read on the server, in the vault.

const EXIF = [0x45, 0x78, 0x69, 0x66, 0, 0];
/** One part of a JPEG holds no more. */
const MOST = 0xffff - 2 - EXIF.length;

/** The Exif block of a JPEG, HEIC, AVIF, PNG or WebP: a TIFF head with the word "Exif" just before it. */
export function exifOf(b: Uint8Array): Uint8Array | null {
	for (let i = 4; i + 8 < b.length; i++) {
		const le = b[i] === 0x49 && b[i + 1] === 0x49 && b[i + 2] === 42 && b[i + 3] === 0;
		if (!le && !(b[i] === 0x4d && b[i + 1] === 0x4d && b[i + 2] === 0 && b[i + 3] === 42)) continue;
		if (!/exif/i.test(String.fromCharCode(...b.subarray(Math.max(0, i - 12), i)))) continue;
		// A JPEG says how long it is; for the others the rest of the file does no harm behind it.
		const jpeg = i >= 10 && b[i - 10] === 0xff && b[i - 9] === 0xe1;
		const size = jpeg ? b[i - 8] * 256 + b[i - 7] - 2 - EXIF.length : MOST;
		return b.slice(i, i + Math.min(MOST, Math.max(0, size)));
	}
	return null;
}
/** The picture is drawn the right way up already: the block must not turn it once more. */
function upright(t: Uint8Array): Uint8Array {
	const v = new DataView(t.buffer, t.byteOffset, t.byteLength);
	const le = t[0] === 0x49;
	const at = v.getUint32(4, le);
	if (at + 2 > t.length) return t;
	for (let n = v.getUint16(at, le), e = at + 2; n > 0 && e + 12 <= t.length; n--, e += 12) if (v.getUint16(e, le) === 0x0112) v.setUint16(e + 8, 1, le);
	return t;
}
/** The drawn JPEG with the camera data of the photo that it was drawn from. */
export async function withCameraData(jpeg: Blob, from: Blob): Promise<Blob> {
	try {
		const t = exifOf(new Uint8Array(await from.arrayBuffer()));
		if (!t || t.length < 8) return jpeg;
		const size = 2 + EXIF.length + t.length;
		return new Blob([new Uint8Array([0xff, 0xd8, 0xff, 0xe1, size >> 8, size & 255, ...EXIF]), upright(t) as BlobPart, jpeg.slice(2)], { type: 'image/jpeg' });
	} catch {
		return jpeg; // the photo counts, not its data
	}
}
