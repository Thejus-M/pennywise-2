import { expect, test } from 'vitest';
import { codeFrom } from './ask.ts';

test('a code is found in every way it can be pasted', () => {
	expect(codeFrom('123456', 6)).toBe('123456');
	expect(codeFrom(' 123 456\n', 6)).toBe('123456');
	expect(codeFrom('123-456', 6)).toBe('123456');
	expect(codeFrom('Dear customer, 123456 is the OTP for login 98. Call 1800112211.', 6)).toBe('123456');
	expect(codeFrom('Your OTP: 4321', 4)).toBe('4321');
});

test('typing one digit after another keeps what is there', () => {
	expect(codeFrom('12', 6)).toBe('12');
	expect(codeFrom('12a', 6)).toBe('12');
	expect(codeFrom('1234567', 6)).toBe('123456');
	expect(codeFrom('no digits', 6)).toBe('');
});
