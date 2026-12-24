import { expect, it } from 'vitest';
import { codeText, groupsOf, sameGroup } from './recovery';

it('splits the code into its groups, with and without dashes', () => {
	expect(groupsOf('FAKE-CODE-ABCD')).toEqual(['FAKE', 'CODE', 'ABCD']);
	expect(groupsOf('FAKECODE')).toEqual(['FAKE', 'CODE']);
});
it('takes small letters and look-alikes, and nothing else', () => {
	expect(sameGroup(' a01 8', 'AOIB')).toBe(true);
	expect(sameGroup('AOIC', 'AOIB')).toBe(false);
	expect(sameGroup('', '')).toBe(false);
});
it('the file has the code and the name', () => {
	expect(codeText(['FAKE1', 'FAKE2'], 'anu', new Date(2026, 0, 2))).toContain('FAKE1-FAKE2\n\nUsername: anu');
});
