// The text of a picture, read on this device: one small model finds the lines of print, another one
// reads each line. The models (PP-OCRv5 mobile, Apache 2.0) come from this app's own server.
import { LETTERS } from './letters.ts';

export type Pic = { data: Uint8Array | Uint8ClampedArray; w: number; h: number }; // RGBA
export type Word = { text: string; x: number; y: number; w: number; h: number; sure: number };
/** Numbers in, numbers out: the two models behind one shape, so that a test needs no model. */
export type Run = (x: Float32Array, dims: [number, number, number, number]) => Promise<{ data: Float32Array; dims: readonly number[] }>;
type Box = { x0: number; y0: number; x1: number; y1: number };

/** The long side for the finder. Small print on a long bill needs more than the model's own 960. */
const LONG = 1440;
const MEAN = [0.485, 0.456, 0.406], STD = [0.229, 0.224, 0.225];

/** A part of the picture as model input (blue, green, red), each point the mean of what it covers. */
function sample(p: Pic, b: Box, w: number, h: number, value: (v: number, c: number) => number, wide = w): Float32Array {
	const out = new Float32Array(3 * h * wide);
	const [sx, sy] = [(b.x1 - b.x0) / w, (b.y1 - b.y0) / h];
	const [nx, ny] = [Math.min(4, Math.max(1, Math.round(sx))), Math.min(4, Math.max(1, Math.round(sy)))];
	for (let y = 0; y < h; y++)
		for (let x = 0; x < w; x++) {
			let r = 0, g = 0, bl = 0;
			for (let j = 0; j < ny; j++)
				for (let i = 0; i < nx; i++) {
					const fx = Math.min(p.w - 1.001, Math.max(0, b.x0 + (x + (i + 0.5) / nx) * sx - 0.5));
					const fy = Math.min(p.h - 1.001, Math.max(0, b.y0 + (y + (j + 0.5) / ny) * sy - 0.5));
					const [ix, iy] = [fx | 0, fy | 0];
					const [ax, ay] = [fx - ix, fy - iy];
					const at = (iy * p.w + ix) * 4, below = at + p.w * 4;
					const [k0, k1, k2, k3] = [(1 - ax) * (1 - ay), ax * (1 - ay), (1 - ax) * ay, ax * ay];
					r += p.data[at] * k0 + p.data[at + 4] * k1 + p.data[below] * k2 + p.data[below + 4] * k3;
					g += p.data[at + 1] * k0 + p.data[at + 5] * k1 + p.data[below + 1] * k2 + p.data[below + 5] * k3;
					bl += p.data[at + 2] * k0 + p.data[at + 6] * k1 + p.data[below + 2] * k2 + p.data[below + 6] * k3;
				}
			const n = nx * ny * 255, o = y * wide + x;
			out[o] = value(bl / n, 0);
			out[o + h * wide] = value(g / n, 1);
			out[o + 2 * h * wide] = value(r / n, 2);
		}
	return out;
}

/** The lines of print on the finder's map: each spot of points above 0.3, a little larger. */
export function spots(map: Float32Array, w: number, h: number): Box[] {
	const seen = new Uint8Array(w * h);
	const stack: number[] = [];
	const out: Box[] = [];
	for (let s = 0; s < map.length; s++) {
		if (seen[s] || map[s] <= 0.3) continue;
		let [x0, y0, x1, y1, n, sum] = [w, h, 0, 0, 0, 0];
		seen[s] = 1;
		stack.push(s);
		while (stack.length) {
			const at = stack.pop()!;
			const x = at % w, y = (at / w) | 0;
			n++;
			sum += map[at];
			if (x < x0) x0 = x;
			if (x > x1) x1 = x;
			if (y < y0) y0 = y;
			if (y > y1) y1 = y;
			for (const [to, ok] of [[at - 1, x > 0], [at + 1, x < w - 1], [at - w, y > 0], [at + w, y < h - 1]] as const)
				if (ok && !seen[to] && map[to] > 0.3) (seen[to] = 1), stack.push(to);
		}
		const [bw, bh] = [x1 - x0 + 1, y1 - y0 + 1];
		if (n < 10 || bh < 3 || sum / n < 0.55) continue;
		// The map shows the heart of a line only; the model's own rule gives the rest back.
		const grow = (bw * bh * 1.5) / (2 * (bw + bh));
		out.push({ x0: Math.max(0, x0 - grow), y0: Math.max(0, y0 - grow), x1: Math.min(w, x1 + 1 + grow), y1: Math.min(h, y1 + 1 + grow) });
	}
	return out;
}

/** The letters of one line: the best one at each step, a repeat counts once. */
export function letters(data: Float32Array, steps: number, n: number): { text: string; sure: number } {
	let text = '', sum = 0, count = 0, last = 0;
	for (let t = 0; t < steps; t++) {
		let best = 0;
		for (let k = 1; k < n; k++) if (data[t * n + k] > data[t * n + best]) best = k;
		if (best && best !== last) {
			text += LETTERS[best] ?? '';
			sum += data[t * n + best];
			count++;
		}
		last = best;
	}
	return { text: text.trim(), sure: count ? sum / count : 0 };
}

/** The picture turned to the right (`left`: to the left) by 90 degrees. */
export function turned(p: Pic, left = false): Pic {
	const from = new Uint32Array(p.data.buffer, p.data.byteOffset, p.w * p.h);
	const to = new Uint32Array(p.w * p.h);
	for (let y = 0; y < p.h; y++) for (let x = 0; x < p.w; x++) to[left ? (p.w - 1 - x) * p.h + y : x * p.h + (p.h - 1 - y)] = from[y * p.w + x];
	return { data: new Uint8Array(to.buffer), w: p.h, h: p.w };
}

/** Every word of the picture. A photo that lies on its side has standing lines: it is read turned, both ways. */
export async function words(p: Pic, find: Run, read: Run): Promise<Word[]> {
	const { words: up, standing } = await upright(p, find, read);
	if (!standing) return up;
	const size = (ws: Word[]) => ws.reduce((n, w) => n + w.text.length * w.sure, 0);
	const right = (await upright(turned(p), find, read)).words;
	const left = (await upright(turned(p, true), find, read)).words;
	return [up, right, left].sort((a, b) => size(b) - size(a))[0];
}

async function upright(p: Pic, find: Run, read: Run): Promise<{ words: Word[]; standing: boolean }> {
	const k = Math.min(1, LONG / Math.max(p.w, p.h));
	const [w, h] = [p.w, p.h].map((v) => Math.max(32, Math.round((v * k) / 32) * 32));
	const map = await find(sample(p, { x0: 0, y0: 0, x1: p.w, y1: p.h }, w, h, (v, c) => (v - MEAN[c]) / STD[c]), [1, 3, h, w]);
	const [kx, ky] = [p.w / w, p.h / h];
	const all = spots(map.data, w, h);
	const tall = all.filter((s) => (s.y1 - s.y0) * ky > (s.x1 - s.x0) * kx * 1.5).length;
	const standing = tall > 3 && tall > all.length / 2;
	const out: Word[] = [];
	for (const s of standing ? [] : all) {
		const b = { x0: s.x0 * kx, y0: s.y0 * ky, x1: s.x1 * kx, y1: s.y1 * ky };
		const wide = Math.min(1600, Math.max(16, Math.round((48 * (b.x1 - b.x0)) / (b.y1 - b.y0))));
		const pad = Math.ceil(wide / 32) * 32;
		const r = await read(sample(p, b, wide, 48, (v) => v * 2 - 1, pad), [1, 3, 48, pad]);
		const { text, sure } = letters(r.data, r.dims[1], r.dims[2]);
		if (text && sure >= 0.5) out.push({ text, sure, x: b.x0, y: b.y0, w: b.x1 - b.x0, h: b.y1 - b.y0 });
	}
	return { words: out, standing };
}

/** The words as printed lines, top to bottom. */
export function lines(all: Word[]): string[] {
	const tall = all.map((w) => w.h).sort((a, b) => a - b);
	const band = (tall[tall.length >> 1] ?? 10) * 0.6;
	const mid = (w: Word) => w.y + w.h / 2;
	const rows: Word[][] = [];
	for (const w of [...all].sort((a, b) => mid(a) - mid(b))) {
		const row = rows.findLast((r) => Math.abs(mid(r[0]) - mid(w)) <= band);
		if (row) row.push(w);
		else rows.push([w]);
	}
	return rows.map((r) => r.sort((a, b) => a.x - b.x).map((w) => w.text).join(' '));
}
