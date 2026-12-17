/** What a bank asks for during a fetch. */
export interface Ask {
	/** New for each question. */
	n: number;
	kind: 'otp' | 'captcha' | 'text' | 'oauth';
	/** Length of the code (`otp`). */
	digits: number;
	/** The CAPTCHA as a data: URL. */
	picture: string;
	url: string;
	/** The server sends a code copied on its PC by itself (`otp`). */
	clipboard: boolean;
}

/** The one-time code in a typed or pasted text: "123456", "123 456" or a whole
 *  SMS. A number of exactly the right length wins over other numbers. */
export function codeFrom(text: string, len: number): string {
	const exact = text.match(new RegExp(`(?<!\\d)\\d{${len}}(?!\\d)`));
	if (exact) return exact[0];
	const split = text.match(new RegExp(`(?<!\\d)\\d(?:[ -]?\\d){${len - 1}}(?!\\d)`));
	return (split ? split[0] : text).replace(/\D/g, '').slice(0, len);
}
