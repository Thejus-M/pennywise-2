import { describe, expect, it } from 'vitest';
import { faultText } from './fault.ts';

describe('faultText', () => {
	it('keeps the kind and message, never a digit', () => {
		const t = faultText(new TypeError("Cannot read properties of undefined (reading 'category') at 1234"));
		expect(t).toBe("TypeError: Cannot read properties of undefined (reading 'category') at #");
		expect(faultText(new Error('₹1,500 to x@ybl'))).not.toMatch(/[0-9@₹]/);
	});
});
