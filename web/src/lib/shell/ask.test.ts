import { describe, expect, it } from 'vitest';
import { askOf, codeFrom } from './ask';

describe('the code in a text', () => {
	it('takes a plain, a spaced and an SMS code of any length', () => {
		expect(codeFrom('123456', 6)).toBe('123456');
		expect(codeFrom('1234 5678', 8)).toBe('12345678');
		expect(codeFrom('Use 4821 for your card ending 99887766', 4)).toBe('4821');
	});
});
describe('the question of a fetch', () => {
	it('keeps the kind, so a picture of letters is no row of number boxes', () => {
		const a = askOf({ asks: 1, status: 'need_input', need: { kind: 'captcha', png_b64: 'AAAA' } });
		expect([a.kind, a.picture]).toEqual(['captcha', 'data:image/png;base64,AAAA']);
	});
	it("shows the bank's own question", () => {
		expect(askOf({ asks: 1, status: 'need_input', need: { kind: 'text', prompt: 'Your first school?' } }).prompt).toBe('Your first school?');
	});
	it('uses the length of the code, and says why it asks again', () => {
		const a = askOf({ asks: 2, status: 'need_otp', progress: ['Checking', 'That OTP expired.'], need: { digits: 8 } });
		expect([a.kind, a.digits, a.why]).toEqual(['otp', 8, 'That OTP expired.']);
		expect(askOf({ asks: 1, status: 'need_otp', progress: ['x'], need: {} }).why).toBe('');
	});
	it('opens only a safe address', () => {
		expect(askOf({ asks: 1, status: 'need_input', need: { kind: 'oauth', url: 'javascript:1' } }).url).toBe('');
	});
});
