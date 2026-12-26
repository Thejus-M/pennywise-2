// A bill as a PDF: each page becomes a picture, here on the device. The library loads only when a
// PDF is added. Its own fonts and picture decoders come from this app, never from the internet.

import { lines } from './read/ocr.ts';

/** Said to the user as it is (`status`: as the server says a refused photo). */
const refuse = (message: string) => Object.assign(new Error(message), { status: 400 });

/** More pages than this is no bill. */
export const MAX_PAGES = 10;
/** The long side of a page picture: small print on A4 stays sharp for the reader. */
const SIDE = 2400;

const files = {
	...import.meta.glob<string>('/node_modules/pdfjs-dist/standard_fonts/*.{pfb,ttf}', { query: '?url', import: 'default', eager: true }),
	...import.meta.glob<string>('/node_modules/pdfjs-dist/wasm/{jbig2,openjpeg,qcms_bg}.wasm', { query: '?url', import: 'default', eager: true })
};
const urls = new Map(Object.entries(files).map(([path, url]) => [path.slice(path.lastIndexOf('/') + 1), url]));
class Own {
	async fetch({ filename }: { filename: string }): Promise<Uint8Array> {
		const url = urls.get(filename);
		if (!url) throw new Error('not in this app: ' + filename);
		const r = await fetch(url);
		if (!r.ok) throw new Error('could not load ' + filename);
		return new Uint8Array(await r.arrayBuffer());
	}
}

export const isPdf = (f: File) => f.type === 'application/pdf' || /\.pdf$/i.test(f.name);

async function open(file: File) {
	const lib = await import('pdfjs-dist');
	const { default: worker } = await import('pdfjs-dist/build/pdf.worker.min.mjs?url');
	lib.GlobalWorkerOptions.workerSrc = worker;
	const task = lib.getDocument({
		data: new Uint8Array(await file.arrayBuffer()),
		BinaryDataFactory: Own,
		useWorkerFetch: false,
		// The page's rules (CSP) allow no font from data: the letters are drawn as shapes.
		disableFontFace: true,
		enableXfa: false
	});
	return { lib, task };
}

/** The printed text of a PDF as lines, when it has any; null when it has a password or cannot be opened. */
export async function pdfText(file: File): Promise<string[] | null> {
	const { lib, task } = await open(file);
	try {
		task.onPassword = () => void task.destroy();
		const doc = await task.promise;
		const out: string[] = [];
		for (let n = 1; n <= Math.min(doc.numPages, MAX_PAGES); n++) {
			const page = await doc.getPage(n);
			// As the page is seen: a file can hold it on its side.
			const seen = page.getViewport({ scale: 1 }).transform;
			const { items } = await page.getTextContent();
			const words = items.flatMap((i) => {
				if (!('str' in i) || !i.str.trim()) return [];
				const [, , , , x, y] = lib.Util.transform(seen, i.transform);
				return [{ text: i.str.trim(), sure: 1, x, y, w: i.width, h: i.height || 8 }];
			});
			out.push(...lines(words));
		}
		return out;
	} catch {
		return null;
	} finally {
		void task.destroy();
	}
}

/** The pages as JPEG files. `password` is asked for only when the file has one; null means "stop". */
export async function pdfPages(file: File, password: (wrong: boolean) => Promise<string | null>): Promise<File[]> {
	const { lib, task } = await open(file);
	const asked = new Promise<never>((_, no) => {
		task.onPassword = (use: (p: string) => void, reason: number) => {
			void password(reason === lib.PasswordResponses.INCORRECT_PASSWORD).then((p) => {
				if (p !== null) return use(p);
				no(refuse(`"${file.name}" has a password.`));
			});
		};
	});
	try {
		const doc = await Promise.race([task.promise, asked]);
		if (doc.numPages > MAX_PAGES) throw refuse(`"${file.name}" has ${doc.numPages} pages. A bill can have ${MAX_PAGES} at most.`);
		const out: File[] = [];
		for (let n = 1; n <= doc.numPages; n++) {
			const page = await doc.getPage(n);
			const one = page.getViewport({ scale: 1 });
			const viewport = page.getViewport({ scale: Math.min(4, SIDE / Math.max(one.width, one.height)) });
			const canvas = document.createElement('canvas');
			canvas.width = Math.ceil(viewport.width);
			canvas.height = Math.ceil(viewport.height);
			await page.render({ canvas, viewport, background: '#fff' }).promise;
			const jpg = await new Promise<Blob | null>((ok) => canvas.toBlob(ok, 'image/jpeg', 0.9));
			canvas.width = canvas.height = 0; // a phone gives the memory back at once
			if (!jpg) throw new Error('no picture');
			out.push(new File([jpg], file.name.replace(/\.pdf$/i, '') + (n > 1 ? ` ${n}` : '') + '.jpg', { type: 'image/jpeg', lastModified: file.lastModified }));
		}
		return out;
	} catch (e) {
		if ((e as { status?: number }).status) throw e;
		throw refuse(`"${file.name}" could not be opened as a PDF.`);
	} finally {
		void task.destroy();
	}
}
