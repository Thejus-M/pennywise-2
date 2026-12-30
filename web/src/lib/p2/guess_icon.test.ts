import { expect, test } from 'vitest';
import { guessIcon, hasIcon } from './catIcons.ts';
test('a new category finds an icon from its name, or none', () => {
	const i = guessIcon('Mutual funds');
	expect(i === '' || hasIcon(i)).toBe(true);
	expect(guessIcon('Zqxv')).toBe('');
});
