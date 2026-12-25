// What the bill reader does with one photo now, in plain words. The server says it (`/bills/{id}/live`).
/* eslint-disable @typescript-eslint/no-explicit-any */
import { grouped } from '#lib/format.ts';
export type ReadLive = {
	stage: string; text: string; place?: number; of?: number; behind?: string; step?: string; seconds?: number; job?: string; model?: string; home?: boolean; tokens_in?: number; tokens?: number; /** The model's own words before its answer. */ thought?: string;
};
export type ReadWords = { /** 0 waits, 1 loads, 2 looks, 3 writes. */ at: number; head: string; why: string; facts: string[] };

export const STEPS = ['In line', 'Model', 'Photo', 'Answer'];
const time = (s: number) => (s < 60 ? `${s} s` : `${Math.floor(s / 60)} min ${s % 60} s`);

function rate(facts: string[], n: number, s: number): string[] {
	if (n > 5 && s > 1) facts.splice(-1, 0, `${Math.max(0.1, Math.round((n / s) * 10) / 10)} a second`);
	return facts;
}

export function readWords(l: ReadLive): ReadWords {
	const s = Math.max(0, Math.round(l.seconds ?? 0));
	const n = l.tokens ?? 0;
	const facts: string[] = [];
	if (l.model) facts.push(`${l.model.replace(/ \(home server\)$/, '')}, ${l.home ? 'on the home server' : 'on the laptop'}`);
	if (l.tokens_in) facts.push(`about ${grouped(l.tokens_in, 0)} tokens in`);
	if (n) facts.push(`${grouped(n, 0)} tokens out`);
	if (l.stage === 'waiting') {
		const before = (l.place ?? 1) - 1;
		const why = l.behind === 'bill' ? (before > 1 ? `${before} photos come before this one.` : 'The model reads another photo first.')
			: l.behind === 'ai' ? 'The AI was finding categories. It stops for this photo.'
			: 'It starts in a moment.';
		return { at: 0, head: 'Waits for its turn', why, facts: [time(s)] };
	}
	facts.push(time(s));
	const cats = l.job === 'classify' || l.stage === 'categories';
	switch (l.step) {
		case 'load':
			return { at: 1, head: 'The model is loading', why: 'It goes into the memory first. This takes a minute or two the first time. No text comes yet.', facts };
		case 'prompt':
			return { at: 2, head: cats ? 'The model reads the items' : 'The model looks at the photo', why: cats ? 'The bill is read. Now it finds the categories.' : `The model is loaded and works. It looks at all of the photo before it writes the first word${l.home ? '' : ', and that is slow on this computer'}.`, facts };
		case 'think':
			return { at: 3, head: 'The model thinks', why: 'Its answer comes after this.', facts: rate(facts, n, s) };
		case 'write': {
			rate(facts, n, s);
			return { at: 3, head: cats ? 'The model finds the categories' : l.job === 'retry' ? 'The model reads the bill once more' : 'The model writes the bill', why: '', facts };
		}
		default:
			return { at: 1, head: 'Starts the reader', why: 'It looks for a free model: the server at home first, then this computer.', facts };
	}
}
