// Reading a bill on this device, for the time without the server. A PDF with text needs nothing.
// A photo needs two small models and their engine: they are downloaded once, when the user asks.
import { isPdf, pdfPages, pdfText } from '#lib/pdf.ts';
import type { Hello } from './worker.ts';

const CACHE = 'pw-read-5';
const MODELS = ['/read/find-v5.onnx', '/read/letters-v5.onnx'] as const;
/** For the words on the button. */
export const SIZE_MB = 28;
/** A page of a bill has more letters than this; less is a picture with a caption. */
const TEXT = 40;
const SIDE = 2000;

let worker: Worker | undefined;
let engine: Promise<string> | undefined;
let loaded = false;
let n = 0;
let idle: ReturnType<typeof setTimeout> | undefined;
const waits = new Map<number, { ok: (l: string[]) => void; no: (e: Error) => void }>();

function start(): Promise<string> {
	return (engine ??= new Promise((ok, no) => {
		worker = new Worker(new URL('./worker.ts', import.meta.url), { type: 'module' });
		worker.onerror = () => (no(new Error('The reader did not start.')), close());
		worker.onmessage = ({ data }: MessageEvent<Hello | { id: number; lines?: string[]; error?: string }>) => {
			if ('engine' in data) return ok(new URL(data.engine, location.href).pathname);
			const w = waits.get(data.id);
			waits.delete(data.id);
			if (data.lines) w?.ok(data.lines);
			else w?.no(new Error(data.error));
		};
	}));
}
/** The models take about 150 MB of memory: they go when nothing was read for a while. */
function close() {
	worker?.terminate();
	worker = engine = undefined;
	loaded = false;
	for (const w of waits.values()) w.no(new Error('The reader stopped.'));
	waits.clear();
}

/** Can this browser do it at all? */
export const canRead = () => typeof Worker !== 'undefined' && typeof WebAssembly !== 'undefined' && typeof caches !== 'undefined';

export async function hasModels(): Promise<boolean> {
	if (!canRead()) return false;
	const c = await caches.open(CACHE).catch(() => null);
	return !!c && (await c.keys()).length === MODELS.length + 1;
}

/** Download what is missing. `done`: 0 to 1. */
export async function getModels(done: (part: number) => void): Promise<void> {
	const c = await caches.open(CACHE);
	const all = [await start(), ...MODELS];
	for (const old of await c.keys()) if (!all.includes(new URL(old.url).pathname)) await c.delete(old);
	let got = 0;
	for (const url of all) {
		if (await c.match(url)) continue;
		const r = await fetch(url);
		// A server without the models answers with the app's own page.
		if (!r.ok || !r.body || r.headers.get('content-type')?.includes('html')) throw new Error('This server does not have the reader for phones.');
		const parts: BlobPart[] = [];
		const body = r.body.getReader();
		for (let p = await body.read(); !p.done; p = await body.read()) {
			parts.push(p.value as BlobPart);
			got += p.value.length;
			done(Math.min(0.99, got / (SIZE_MB * 1e6)));
		}
		const file = new Blob(parts, { type: r.headers.get('content-type') ?? '' });
		await c.put(url, new Response(file, { headers: { 'content-type': file.type } }));
	}
	done(1);
}
export async function dropModels(): Promise<void> {
	close();
	await caches.delete(CACHE);
}

async function pixels(file: Blob) {
	const b = await createImageBitmap(file, { imageOrientation: 'from-image' });
	const k = Math.min(1, SIDE / Math.max(b.width, b.height));
	const canvas = document.createElement('canvas');
	[canvas.width, canvas.height] = [Math.round(b.width * k), Math.round(b.height * k)];
	const g = canvas.getContext('2d', { willReadFrequently: true })!;
	g.fillStyle = '#fff';
	g.fillRect(0, 0, canvas.width, canvas.height);
	g.imageSmoothingQuality = 'high';
	g.drawImage(b, 0, 0, canvas.width, canvas.height);
	b.close();
	const { data, width: w, height: h } = g.getImageData(0, 0, canvas.width, canvas.height);
	canvas.width = canvas.height = 0; // a phone gives the memory back at once
	return { data, w, h };
}

/** The printed lines of a photo or PDF; null when this device cannot read it (no models, or a password). */
export async function readHere(file: File): Promise<string[] | null> {
	let photo: Blob = file;
	if (isPdf(file)) {
		const text = await pdfText(file);
		if (!text) return null;
		if (text.join('').length >= TEXT) return text;
		photo = (await pdfPages(file, async () => null))[0];
	}
	if (!(await hasModels())) return null;
	clearTimeout(idle);
	try {
		await start();
		if (!loaded) {
			const c = await caches.open(CACHE);
			// The engine of the build that was open when the models came: any build's worker takes it only when it is its own.
			const [wasm, ...models] = await Promise.all([await start(), ...MODELS].map(async (u) => (await c.match(u))?.arrayBuffer()));
			if (!wasm || models.some((m) => !m)) return null;
			worker!.postMessage({ models, wasm }, [wasm, ...(models as ArrayBuffer[])]);
			loaded = true;
		}
		const pic = await pixels(photo);
		const id = ++n;
		return await new Promise<string[]>((ok, no) => {
			waits.set(id, { ok, no });
			worker!.postMessage({ id, pic }, [pic.data.buffer]);
		});
	} finally {
		clearTimeout(idle);
		if (!waits.size) idle = setTimeout(close, 30_000);
	}
}
