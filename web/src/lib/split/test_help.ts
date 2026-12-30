// For tests: a split where each line starts as mine, and who joins is on every line that all share.
// The app itself puts nobody on an item (state.ts).
import * as S from './state.ts';

export const start = (_: null, lines: S.Line[]): S.Draft => S.setAll(S.load(null, lines), 'mine');
export function join(d: S.Draft, name: string): S.Draft {
	const before = ['You', ...d.people];
	const next = S.addPerson(d, name);
	return { ...next, items: d.items.map((t) => (before.every((n) => t.people.includes(n)) && t.mode === 'even' ? { ...t, people: [...t.people, name] } : t)) };
}
