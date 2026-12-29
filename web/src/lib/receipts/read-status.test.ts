import { expect, test } from 'vitest';
import { readWords } from './read-status.ts';

test('waiting says for what', () => {
	expect(readWords({ stage: 'waiting', text: '', place: 1, of: 1, behind: 'ai', seconds: 4 })).toEqual({ at: 0, head: 'Waits for its turn', why: 'The AI was finding categories. It stops for this photo.', facts: ['4 s'] });
	expect(readWords({ stage: 'waiting', text: '', place: 3, of: 3, behind: 'bill' }).why).toBe('2 photos come before this one.');
});
test('the model loads, looks, writes; the tokens and the speed show', () => {
	const base = { stage: 'reading', text: '', model: 'm:1', home: false, tokens_in: 1234, job: 'read' };
	expect(readWords({ ...base, step: 'load', seconds: 65 })).toMatchObject({ at: 1, head: 'The model is loading', facts: ['m:1, on the laptop', 'about 1,234 tokens in', '1 min 5 s'] });
	expect(readWords({ ...base, step: 'prompt', seconds: 9 }).at).toBe(2);
	expect(readWords({ ...base, step: 'write', tokens: 40, seconds: 10 }).facts).toEqual(['m:1, on the laptop', 'about 1,234 tokens in', '40 tokens out', '4 a second', '10 s']);
	expect(readWords({ ...base, home: true, model: 'q (home server)', step: 'prompt' }).facts[0]).toBe('q, on the home server');
});
test('nothing known yet is said too', () => expect(readWords({ stage: 'reading', text: '' }).head).toBe('Starts the reader'));
test('the laptop says why it is not the home server', () => {
	const l = { stage: 'reading', text: '', model: 'm:1', home: false, step: 'think' };
	expect(readWords({ ...l, why: 'busy' }).why).toBe('The home server is busy with another job, so this computer reads it. Its answer comes after this.');
	expect(readWords({ ...l, home: true, why: 'busy' }).why).toBe('Its answer comes after this.');
	expect(readWords({ stage: 'reading', text: '', step: 'home' }).head).toBe('Waits for the home server');
});

test('how much of the photo it has looked at shows, before the first word', () => {
	const w = readWords({ stage: 'reading', text: '', step: 'prompt', job: 'read', home: true, model: 'Demo', looked: 450, look_of: 900 });
	expect([w.seen, w.head]).toEqual([0.5, 'The model looks at the photo']);
	expect(w.facts.join(' · ')).toContain('50% seen: 450 of 900 tokens');
	expect(readWords({ stage: 'reading', text: '', step: 'prompt' }).seen).toBeUndefined();
});
