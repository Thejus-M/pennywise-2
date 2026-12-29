// Reads one picture at a time, away from the page so that taps still answer.
import * as ort from 'onnxruntime-web/wasm';
import wasm from 'onnxruntime-web/ort-wasm-simd-threaded.wasm?url';
import { lines, words, type Pic, type Run } from './ocr.ts';

type Ask = { id: number; pic: Pic } | { models: [ArrayBuffer, ArrayBuffer]; wasm: ArrayBuffer };
let ready: Promise<[Run, Run]> | undefined;

/** Where the engine is: the page saves it with the models. */
export type Hello = { engine: string };
const say = (m: unknown) => (self as unknown as Worker).postMessage(m);

async function open(model: ArrayBuffer): Promise<Run> {
	const s = await ort.InferenceSession.create(new Uint8Array(model), { executionProviders: ['wasm'], logSeverityLevel: 3 });
	return async (x, dims) => {
		const input = new ort.Tensor('float32', x, dims);
		const out = (await s.run({ [s.inputNames[0]]: input }))[s.outputNames[0]];
		return { data: out.data as Float32Array, dims: out.dims };
	};
}

self.onmessage = async ({ data }: MessageEvent<Ask>) => {
	if ('models' in data) {
		ort.env.wasm.numThreads = 1; // more need headers that this app does not send
		ort.env.wasm.wasmBinary = data.wasm;
		ort.env.logLevel = 'error';
		ready = (async () => [await open(data.models[0]), await open(data.models[1])])();
		ready.catch(() => undefined);
		return;
	}
	try {
		if (!ready) throw new Error('no models');
		const [find, read] = await ready;
		say({ id: data.id, lines: lines(await words(data.pic, find, read)) });
	} catch (e) {
		say({ id: data.id, error: (e as Error).message });
	}
};
say({ engine: wasm } satisfies Hello);
