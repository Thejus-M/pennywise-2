// Reading a bill on this device: a first look, before the server's full reading. A PDF with text needs nothing.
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
/** An old phone needs half a minute for a long bill. After this it is stuck. */
const MOST_MS = 120_000;
/** The reason that the switch in Settings can change. */
export const NO_READER = 'The reader is not on this device.';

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
			else w?.no(new Error('The reader stopped on this device. It can need more memory than is free.')), close();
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

/** Why this browser cannot do it at all; '' when it can. */
export const whyNot = () =>
	globalThis.isSecureContext === false ? 'This address is not encrypted, so the browser cannot keep the reader.'
	: typeof Worker === 'undefined' || typeof WebAssembly === 'undefined' || typeof caches === 'undefined' ? 'This browser cannot run the reader.'
	: '';
export const canRead = () => !whyNot();

export async function hasModels(): Promise<boolean> {
	if (!canRead()) return false;
	try {
		if (!(await caches.has(CACHE))) return false;
		const have = (await (await caches.open(CACHE)).keys()).map((k) => new URL(k.url).pathname);
		// The engine can be the one of an older build: `readHere` gets the new one.
		return MODELS.every((m) => have.includes(m)) && have.length > MODELS.length;
	} catch {
		return false;
	}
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

/** The picture of a photo or of the first page of a PDF; the text itself when the PDF has it. */
async function open(file: File): Promise<Blob | string[]> {
	if (!isPdf(file)) return file;
	const text = await pdfText(file);
	if (!text) throw new Error('This PDF has a password, or it does not open.');
	return text.join('').length >= TEXT ? text : (await pdfPages(file, async () => null))[0];
}

/** The printed lines of a photo or PDF. It throws the reason, in words for the user, when this device cannot read it. */
export async function readHere(file: File): Promise<string[]> {
	const photo = await open(file);
	if (Array.isArray(photo)) return photo;
	if (!(await hasModels())) throw new Error(whyNot() || NO_READER);
	clearTimeout(idle);
	let late: ReturnType<typeof setTimeout> | undefined;
	try {
		if (!loaded) await load();
		const pic = await pixels(photo).catch(() => {
			throw new Error('This browser cannot open this kind of photo.');
		});
		const id = ++n;
		return await new Promise<string[]>((ok, no) => {
			waits.set(id, { ok, no });
			late = setTimeout(() => (no(new Error('It took too long on this device.')), close()), MOST_MS);
			worker!.postMessage({ id, pic }, [pic.data.buffer]);
		});
	} finally {
		clearTimeout(late);
		clearTimeout(idle);
		if (!waits.size) idle = setTimeout(close, 30_000);
	}
}
async function load() {
	const all = [await start(), ...MODELS];
	const c = await caches.open(CACHE);
	const files = async () => await Promise.all(all.map(async (u) => (await c.match(u))?.arrayBuffer()));
	let got = await files();
	if (got.some((f) => !f)) {
		// A new build of the app brought a new engine: the old one does not fit it.
		await getModels(() => undefined).catch(() => {
			throw new Error('The reader needs a small update, and the server does not answer.');
		});
		got = await files();
	}
	if (got.some((f) => !f)) throw new Error(NO_READER);
	const [wasm, ...models] = got as ArrayBuffer[];
	worker!.postMessage({ models, wasm }, [wasm, ...models]);
	loaded = true;
}
