/** What a bank asks for during a fetch. */
export interface Ask {
	/** New for each question. */
	n: number;
	kind: 'otp' | 'captcha' | 'text' | 'oauth';
	/** Length of the code (`otp`). */
	digits: number;
	/** The CAPTCHA as a data: URL. */
	picture: string;
	/** The bank's own question (`text`). */
	prompt: string;
	/** The sign-in page to open (`oauth`). */
	url: string;
	/** The server sends a code copied on its PC by itself (`otp`). */
	clipboard: boolean;
	/** The end of a code that was copied on the PC while another bank could be meant (`otp`). */
	copied: string;
	/** What the bank said about the last answer, when it asks again. */
	why: string;
	/** The last answer was refused (not only: a new code was asked for). */
	wrong: boolean;
}

/** The one-time code in a typed or pasted text: "123456", "123 456" or a whole
 *  SMS. A number of exactly the right length wins over other numbers. */
export function codeFrom(text: string, len: number): string {
	const exact = text.match(new RegExp(`(?<!\\d)\\d{${len}}(?!\\d)`));
	if (exact) return exact[0];
	const split = text.match(new RegExp(`(?<!\\d)\\d(?:[ -]?\\d){${len - 1}}(?!\\d)`));
	return (split ? split[0] : text).replace(/\D/g, '').slice(0, len);
}

/** The code in a copied text, or '' when it is not surely one: digits alone, or an SMS about a code. */
export function copiedCode(text: string, len: number): string {
	const t = text.trim();
	if (/^[\d ]+$/.test(t)) return t.replace(/ /g, '').length === len ? t.replace(/ /g, '') : '';
	if (t.length > 600 || !/otp|code|one.?time/i.test(t)) return '';
	const all = new Set(t.match(new RegExp(`(?<![\\da-z])\\d{${len}}(?![\\da-z])`, 'gi')));
	return all.size === 1 ? [...all][0] : '';
}
/** The bank that a copied SMS names, when it names one only. */
export function bankIn(text: string): string {
	const all = ['sbi', 'axis', 'hdfc', 'icici'].filter((b) => new RegExp(`\\b${b}\\b`, 'i').test(text) || (b === 'sbi' && /state bank/i.test(text)));
	return all.length === 1 ? all[0] : '';
}

/** The question of a running fetch, from the server's job (crates/server/src/jobs.rs). */
export function askOf(job: { asks?: number; status: string; progress?: string[]; need?: Record<string, unknown> | null }): Ask {
	const need = job.need ?? {};
	const text = (k: string) => (typeof need[k] === 'string' ? (need[k] as string) : '');
	const kind = need.kind === 'captcha' || need.kind === 'text' || need.kind === 'oauth' ? need.kind : job.status === 'need_input' ? 'text' : 'otp';
	const digits = Math.round(Number(need.digits) || 6);
	const n = Number(job.asks) || 1;
	const png = text('png_b64');
	// Asked again: the fetcher's last step says why.
	const why = n > 1 && kind === 'otp' ? (job.progress?.at(-1) ?? '') : '';
	return {
		n,
		kind,
		digits: Math.min(8, Math.max(4, digits)),
		picture: png ? `data:image/png;base64,${png}` : '',
		prompt: text('prompt'),
		url: text('url').startsWith('https://') ? text('url') : '',
		clipboard: need.clipboard === true,
		copied: text('copied').replace(/\D/g, ''),
		why,
		wrong: !!why && !/^a new (code|otp)\b/i.test(why)
	};
}
